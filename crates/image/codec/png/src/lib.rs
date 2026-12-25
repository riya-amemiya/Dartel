use dartel_image::{Image, MAX_SIDE};
use hc_internal::inflate::{zlib, zlib_deflate};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const WHOLE: [[usize; 4]; 1] = [[0, 0, 1, 1]];
const ADAM7: [[usize; 4]; 7] = [
    [0, 0, 8, 8],
    [4, 0, 8, 8],
    [0, 4, 4, 8],
    [2, 0, 4, 4],
    [0, 2, 2, 4],
    [1, 0, 2, 2],
    [0, 1, 1, 2],
];
const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

#[derive(Clone, Copy)]
struct Header {
    width: usize,
    height: usize,
    depth: u8,
    color: u8,
    interlaced: bool,
}

impl Header {
    fn parse(data: &[u8], side: u32) -> Option<Header> {
        let &[
            w0,
            w1,
            w2,
            w3,
            h0,
            h1,
            h2,
            h3,
            depth,
            color,
            0,
            0,
            interlace @ (0 | 1),
        ] = data
        else {
            return None;
        };
        let header = Header {
            width: u32::from_be_bytes([w0, w1, w2, w3]) as usize,
            height: u32::from_be_bytes([h0, h1, h2, h3]) as usize,
            depth,
            color,
            interlaced: interlace == 1,
        };
        let sides = 1..=side as usize;
        (sides.contains(&header.width)
            && sides.contains(&header.height)
            && match color {
                0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
                3 => matches!(depth, 1 | 2 | 4 | 8),
                2 | 4 | 6 => matches!(depth, 8 | 16),
                _ => false,
            })
        .then_some(header)
    }

    fn channels(self) -> usize {
        match self.color {
            0 | 3 => 1,
            2 => 3,
            4 => 2,
            _ => 4,
        }
    }

    fn stride(self, columns: usize) -> usize {
        (columns * self.channels() * usize::from(self.depth)).div_ceil(8)
    }

    fn step(self) -> usize {
        (self.channels() * usize::from(self.depth)).div_ceil(8)
    }

    fn passes(self) -> &'static [[usize; 4]] {
        if self.interlaced { &ADAM7 } else { &WHOLE }
    }

    fn extent(self, &[left, top, across, down]: &[usize; 4]) -> (usize, usize) {
        let columns = self.width.saturating_sub(left).div_ceil(across);
        let rows = self.height.saturating_sub(top).div_ceil(down);
        if columns == 0 {
            (0, 0)
        } else {
            (columns, rows)
        }
    }

    fn sample(self, line: &[u8], index: usize) -> u16 {
        match self.depth {
            8 => u16::from(line[index]),
            16 => u16::from_be_bytes([line[2 * index], line[2 * index + 1]]),
            depth => {
                let bit = index * usize::from(depth);
                u16::from(line[bit / 8] >> (8 - usize::from(depth) - bit % 8) & ((1 << depth) - 1))
            }
        }
    }

    fn narrow(self, value: u16) -> u8 {
        match self.depth {
            8 => value as u8,
            16 => (value >> 8) as u8,
            depth => (value * 255 / ((1 << depth) - 1)) as u8,
        }
    }

    fn pixel(self, line: &[u8], column: usize, palette: &[u8], alpha: &[u8]) -> Option<[u8; 4]> {
        let raw = |channel: usize| self.sample(line, column * self.channels() + channel);
        Some(match self.color {
            0 => {
                let gray = self.narrow(raw(0));
                [gray, gray, gray, opacity(alpha, &[raw(0)])]
            }
            2 => [
                self.narrow(raw(0)),
                self.narrow(raw(1)),
                self.narrow(raw(2)),
                opacity(alpha, &[raw(0), raw(1), raw(2)]),
            ],
            3 => {
                let index = usize::from(raw(0));
                let entry = palette.get(3 * index..3 * index + 3)?;
                [
                    entry[0],
                    entry[1],
                    entry[2],
                    alpha.get(index).copied().unwrap_or(u8::MAX),
                ]
            }
            4 => {
                let gray = self.narrow(raw(0));
                [gray, gray, gray, self.narrow(raw(1))]
            }
            _ => [
                self.narrow(raw(0)),
                self.narrow(raw(1)),
                self.narrow(raw(2)),
                self.narrow(raw(3)),
            ],
        })
    }
}

fn opacity(key: &[u8], samples: &[u16]) -> u8 {
    if key.len() == 2 * samples.len()
        && key
            .as_chunks::<2>()
            .0
            .iter()
            .zip(samples)
            .all(|(key, &sample)| u16::from_be_bytes(*key) == sample)
    {
        0
    } else {
        u8::MAX
    }
}

fn crc(kind: [u8; 4], data: &[u8]) -> u32 {
    !kind.iter().chain(data).fold(u32::MAX, |sum, &byte| {
        CRC[usize::from(sum as u8 ^ byte)] ^ (sum >> 8)
    })
}

fn paeth(left: u8, above: u8, corner: u8) -> u8 {
    let (low, high) = (left.min(above), left.max(above));
    let bend = 3 * i16::from(corner) - i16::from(left) - i16::from(above);
    if bend <= i16::from(low) {
        high
    } else if bend >= i16::from(high) {
        low
    } else {
        corner
    }
}

fn unfilter<const STEP: usize>(kind: u8, previous: &[u8], line: &mut [u8]) -> Option<()> {
    let above = previous.as_chunks::<STEP>().0;
    let line = line.as_chunks_mut::<STEP>().0;
    let mut left = [0; STEP];
    match kind {
        0 => {}
        1 => {
            for pixel in line {
                for (byte, left) in pixel.iter_mut().zip(&mut left) {
                    *byte = byte.wrapping_add(*left);
                    *left = *byte;
                }
            }
        }
        2 => {
            for (byte, &above) in line.as_flattened_mut().iter_mut().zip(previous) {
                *byte = byte.wrapping_add(above);
            }
        }
        3 => {
            for (pixel, above) in line.iter_mut().zip(above) {
                for ((byte, left), &above) in pixel.iter_mut().zip(&mut left).zip(above) {
                    *byte = byte.wrapping_add(left.midpoint(above));
                    *left = *byte;
                }
            }
        }
        4 => {
            let mut corner = [0; STEP];
            for (pixel, above) in line.iter_mut().zip(above) {
                for (((byte, left), &corner), &above) in
                    pixel.iter_mut().zip(&mut left).zip(&corner).zip(above)
                {
                    *byte = byte.wrapping_add(paeth(*left, above, corner));
                    *left = *byte;
                }
                corner = *above;
            }
        }
        _ => return None,
    }
    Some(())
}

fn chunk(file: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
    file.extend_from_slice(&(data.len() as u32).to_be_bytes());
    file.extend_from_slice(&kind);
    file.extend_from_slice(data);
    file.extend_from_slice(&crc(kind, data).to_be_bytes());
}

fn scanlines<const CHANNELS: usize>(pixels: &[[u8; 4]], width: usize) -> Vec<u8> {
    let stride = 1 + width * CHANNELS;
    let mut raw = vec![0; pixels.len() / width * stride];
    for (line, row) in raw.chunks_exact_mut(stride).zip(pixels.chunks_exact(width)) {
        for (sample, pixel) in line[1..].as_chunks_mut::<CHANNELS>().0.iter_mut().zip(row) {
            sample.copy_from_slice(&pixel[..CHANNELS]);
        }
    }
    raw
}

#[must_use]
pub fn encode(image: &Image) -> Vec<u8> {
    let pixels = image.pixels.as_chunks::<4>().0;
    let width = image.width.max(1) as usize;
    let (color, raw) = if pixels.iter().fold(u8::MAX, |all, pixel| all & pixel[3]) == u8::MAX {
        (2, scanlines::<3>(pixels, width))
    } else {
        (6, scanlines::<4>(pixels, width))
    };
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&image.width.to_be_bytes());
    header.extend_from_slice(&image.height.to_be_bytes());
    header.extend_from_slice(&[8, color, 0, 0, 0]);
    let mut file = SIGNATURE.to_vec();
    chunk(&mut file, *b"IHDR", &header);
    chunk(&mut file, *b"IDAT", &zlib_deflate(&raw));
    chunk(&mut file, *b"IEND", &[]);
    file
}

#[must_use]
pub fn size(data: &[u8]) -> Option<[u32; 2]> {
    let &[
        0,
        0,
        0,
        13,
        b'I',
        b'H',
        b'D',
        b'R',
        w0,
        w1,
        w2,
        w3,
        h0,
        h1,
        h2,
        h3,
        ..,
    ] = data.strip_prefix(&SIGNATURE)?
    else {
        return None;
    };
    Some([
        u32::from_be_bytes([w0, w1, w2, w3]),
        u32::from_be_bytes([h0, h1, h2, h3]),
    ])
}

#[must_use]
pub fn decode(data: &[u8]) -> Option<Image> {
    decode_within(data, MAX_SIDE)
}

#[must_use]
pub fn decode_within(data: &[u8], side: u32) -> Option<Image> {
    let mut rest = data.strip_prefix(&SIGNATURE)?;
    let mut header = None;
    let (mut palette, mut alpha): (&[u8], &[u8]) = (&[], &[]);
    let mut body = Vec::new();
    loop {
        let (length, tail) = rest.split_first_chunk::<4>()?;
        let (kind, tail) = tail.split_first_chunk::<4>()?;
        let (payload, tail) = tail.split_at_checked(u32::from_be_bytes(*length) as usize)?;
        let (sum, tail) = tail.split_first_chunk::<4>()?;
        if crc(*kind, payload) != u32::from_be_bytes(*sum) {
            return None;
        }
        rest = tail;
        match kind {
            b"IHDR" => header = Some(Header::parse(payload, side)?),
            b"PLTE" => palette = payload,
            b"tRNS" => alpha = payload,
            b"IDAT" => body.extend_from_slice(payload),
            b"IEND" => break,
            _ => {}
        }
    }
    let header = header?;
    let mut raw = zlib(
        &body,
        header
            .passes()
            .iter()
            .map(|pass| header.extent(pass))
            .map(|(columns, rows)| rows * (1 + header.stride(columns)))
            .sum(),
    )?;
    let mut colors = [[0, 0, 0, u8::MAX]; 256];
    for ((color, entry), index) in colors.iter_mut().zip(palette.as_chunks::<3>().0).zip(0..) {
        *color = [
            entry[0],
            entry[1],
            entry[2],
            alpha.get(index).copied().unwrap_or(u8::MAX),
        ];
    }
    let entries = palette.len() / 3;
    let unfilter = match header.step() {
        1 => unfilter::<1>,
        2 => unfilter::<2>,
        3 => unfilter::<3>,
        4 => unfilter::<4>,
        6 => unfilter::<6>,
        _ => unfilter::<8>,
    };
    let blank = vec![0; header.stride(header.width)];
    let mut pixels = vec![0; header.width * header.height * 4];
    let mut rest = raw.as_mut_slice();
    for pass in header.passes() {
        let (columns, rows) = header.extent(pass);
        let stride = header.stride(columns);
        let mut previous = &blank[..stride];
        for row in 0..rows {
            let (scanline, tail) = std::mem::take(&mut rest).split_at_mut_checked(1 + stride)?;
            let (kind, line) = scanline.split_first_mut()?;
            unfilter(*kind, previous, line)?;
            let start = ((pass[1] + row * pass[3]) * header.width + pass[0]) * 4;
            if header.color == 6 && header.depth == 8 && pass[2] == 1 {
                pixels[start..start + line.len()].copy_from_slice(line);
            } else if header.color == 2 && header.depth == 8 && pass[2] == 1 && alpha.is_empty() {
                let row = pixels[start..start + columns * 4].as_chunks_mut::<4>().0;
                for (pixel, &[red, green, blue]) in row.iter_mut().zip(line.as_chunks::<3>().0) {
                    *pixel = [red, green, blue, u8::MAX];
                }
            } else if header.color == 3 && header.depth == 8 && pass[2] == 1 {
                if usize::from(line.iter().copied().fold(0, u8::max)) >= entries {
                    return None;
                }
                let row = pixels[start..start + line.len() * 4].as_chunks_mut::<4>().0;
                for (pixel, &index) in row.iter_mut().zip(line.iter()) {
                    *pixel = colors[usize::from(index)];
                }
            } else {
                for column in 0..columns {
                    pixels[start + column * pass[2] * 4..][..4]
                        .copy_from_slice(&header.pixel(line, column, palette, alpha)?);
                }
            }
            previous = line;
            rest = tail;
        }
    }
    Some(Image {
        width: header.width as u32,
        height: header.height as u32,
        pixels,
    })
}
