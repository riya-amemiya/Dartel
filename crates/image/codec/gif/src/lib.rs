use dartel_image::{Animation, Frame, Image, Repeat};

const TABLE: usize = 4096;
const CHUNK: usize = 1 << 16;
const SLACK: usize = 8;
const INTERLACED: [[usize; 2]; 4] = [[0, 8], [4, 8], [2, 4], [1, 2]];
const PROGRESSIVE: [[usize; 2]; 1] = [[0, 1]];

#[derive(Clone, Copy)]
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.rest.split_first_chunk::<N>()?;
        self.rest = tail;
        Some(*head)
    }

    fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.rest.split_at_checked(count)?;
        self.rest = tail;
        Some(head)
    }

    fn block(&mut self) -> Option<&'a [u8]> {
        let [length] = self.take()?;
        self.bytes(usize::from(length))
    }

    fn skip(&mut self) -> Option<()> {
        while !self.block()?.is_empty() {}
        Some(())
    }

    fn colors(&mut self, packed: u8) -> Option<&'a [u8]> {
        if packed & 0x80 == 0 {
            Some(&[])
        } else {
            self.bytes(3 << (1 + (packed & 7)))
        }
    }

    fn passage(&mut self) -> Option<bool> {
        match self.take()? {
            [0x21] => {
                self.take::<1>()?;
                self.skip()?;
                Some(false)
            }
            [0x2C] => {
                let [.., packed] = self.take::<9>()?;
                self.colors(packed)?;
                self.take::<1>()?;
                self.skip()?;
                Some(true)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Control {
    delay: u16,
    transparent: Option<u8>,
    disposal: u8,
}

#[derive(Clone, Copy)]
enum Disposal {
    Keep,
    Background,
    Previous,
}

struct Table {
    starts: Vec<u64>,
    links: Vec<u32>,
    lengths: Vec<u16>,
}

fn spell(starts: &[u64], links: &[u32], code: usize, length: usize, target: &mut [u8]) {
    let (start, rest) = target.split_at_mut(SLACK);
    start.copy_from_slice(&starts[code & 0xFFF].to_le_bytes());
    let mut walk = code;
    for slot in rest[..length.saturating_sub(SLACK)].iter_mut().rev() {
        let link = links[walk & 0xFFF];
        *slot = link as u8;
        walk = (link >> 8) as usize;
    }
}

struct Sink<'a, F> {
    buffer: &'a mut [u8],
    chunk: usize,
    filled: usize,
    room: usize,
    done: usize,
    total: usize,
    emit: F,
}

impl<F: FnMut(usize, &[u8]) -> Option<()>> Sink<'_, F> {
    fn flush(&mut self) -> Option<bool> {
        (self.emit)(self.done, &self.buffer[..self.filled])?;
        self.done += self.filled;
        self.filled = 0;
        self.room = self.chunk.min(self.total - self.done);
        Some(self.done == self.total)
    }

    fn put(&mut self, mut piece: &[u8]) -> Option<bool> {
        while !piece.is_empty() {
            let (head, tail) = piece.split_at((self.room - self.filled).min(piece.len()));
            self.buffer[self.filled..self.filled + head.len()].copy_from_slice(head);
            self.filled += head.len();
            piece = tail;
            if self.filled == self.room && self.flush()? {
                return Some(true);
            }
        }
        Some(false)
    }
}

fn expand(
    table: &mut Table,
    codes: &[u8],
    bits: usize,
    minimum: u8,
    sink: &mut Sink<'_, impl FnMut(usize, &[u8]) -> Option<()>>,
) -> Option<()> {
    let clear = 1_usize << minimum;
    let starts = &mut table.starts[..TABLE];
    let links = &mut table.links[..TABLE];
    let lengths = &mut table.lengths[..TABLE];
    for (code, ((start, link), length)) in starts
        .iter_mut()
        .zip(links.iter_mut())
        .zip(lengths.iter_mut())
        .take(clear)
        .enumerate()
    {
        *start = code as u64;
        *link = code as u32;
        *length = 1;
    }
    let reset = (clear + 2, u32::from(minimum) + 1, clear << 1, None);
    let (mut next, mut size, mut grow, mut previous) = reset;
    let (mut hold, mut count, mut at) = (0_u64, 0_u32, 0_usize);
    let mut spill = [0; TABLE + SLACK];
    loop {
        if count < size {
            let word: [u8; 8] = codes
                .get(at..)
                .and_then(<[u8]>::first_chunk)
                .copied()
                .unwrap_or_default();
            hold |= u64::from_le_bytes(word) << count;
            at += (63 - count as usize) >> 3;
            count |= 0x38;
        }
        let code = (hold & ((1 << size) - 1)) as usize;
        hold >>= size;
        count -= size;
        if at * 8 - count as usize > bits || code == clear + 1 {
            break;
        }
        if code == clear {
            (next, size, grow, previous) = reset;
            continue;
        }
        match previous {
            None if code < clear => {}
            Some(prior) if code <= next => {
                if next < TABLE {
                    let head = starts[(if code == next { prior } else { code }) & 0xFFF] & 0xFF;
                    let known = lengths[prior & 0xFFF];
                    starts[next & 0xFFF] =
                        starts[prior & 0xFFF] | head.checked_shl(8 * u32::from(known)).unwrap_or(0);
                    links[next & 0xFFF] = (prior as u32) << 8 | head as u32;
                    lengths[next & 0xFFF] = known + 1;
                    next += 1;
                    if next == grow && size < 12 {
                        size += 1;
                        grow <<= 1;
                    }
                }
            }
            _ => return None,
        }
        previous = Some(code);
        let length = usize::from(lengths[code & 0xFFF]);
        let finished = if sink.filled + length <= sink.room {
            spell(
                starts,
                links,
                code,
                length,
                &mut sink.buffer[sink.filled..sink.filled + length.max(SLACK)],
            );
            sink.filled += length;
            sink.filled == sink.room && sink.flush()?
        } else {
            spell(starts, links, code, length, &mut spill[..length.max(SLACK)]);
            sink.put(&spill[..length])?
        };
        if finished {
            return Some(());
        }
    }
    sink.flush().map(|_| ())
}

fn paint(target: &mut [u8], line: &[u8], palette: &[[u8; 4]; 256], transparent: Option<u8>) {
    let pixels = target.as_chunks_mut::<4>().0.iter_mut().zip(line);
    match transparent {
        Some(clear) => {
            for (pixel, &index) in pixels {
                if index != clear {
                    *pixel = palette[usize::from(index)];
                }
            }
        }
        None => {
            for (pixel, &index) in pixels {
                *pixel = palette[usize::from(index)];
            }
        }
    }
}

fn descriptor(data: &[u8]) -> Option<([u8; 7], &[u8])> {
    let rest = data
        .strip_prefix(b"GIF87a")
        .or_else(|| data.strip_prefix(b"GIF89a"))?;
    let (head, tail) = rest.split_first_chunk::<7>()?;
    Some((*head, tail))
}

pub struct Frames<'a> {
    blocks: Reader<'a>,
    reader: Reader<'a>,
    global: &'a [u8],
    screen: Image,
    repeat: Repeat,
    control: Control,
    disposal: Disposal,
    area: [usize; 4],
    saved: Vec<u8>,
    codes: Vec<u8>,
    buffer: Vec<u8>,
    rows: Vec<usize>,
    table: Table,
}

impl Frames<'_> {
    #[must_use]
    pub fn count(&self) -> usize {
        let mut reader = self.blocks;
        std::iter::from_fn(|| reader.passage())
            .filter(|&image| image)
            .count()
    }

    fn extension(&mut self) -> Option<()> {
        match self.reader.take()? {
            [0xF9] => {
                let &[packed, low, high, index, ..] = self.reader.block()? else {
                    return None;
                };
                self.control = Control {
                    delay: u16::from_le_bytes([low, high]),
                    transparent: (packed & 1 == 1).then_some(index),
                    disposal: packed >> 2 & 7,
                };
            }
            [0xFF] => {
                let named = matches!(self.reader.block()?, b"NETSCAPE2.0" | b"ANIMEXTS1.0");
                loop {
                    match self.reader.block()? {
                        [] => return Some(()),
                        &[1, low, high] if named => {
                            self.repeat = match u16::from_le_bytes([low, high]) {
                                0 => Repeat::Forever,
                                count => Repeat::Times(u32::from(count) + 1),
                            };
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        self.reader.skip()
    }

    fn lines(&mut self) -> impl Iterator<Item = &mut [u8]> {
        let [left, top, right, bottom] = self.area;
        let stride = self.screen.width as usize * 4;
        self.screen
            .pixels
            .chunks_exact_mut(stride)
            .take(bottom)
            .skip(top)
            .map(move |line| &mut line[left * 4..right * 4])
    }

    fn restore(&mut self) {
        match self.disposal {
            Disposal::Keep => {}
            Disposal::Background => self.lines().for_each(|line| line.fill(0)),
            Disposal::Previous => {
                let saved = std::mem::take(&mut self.saved);
                let mut rest = saved.as_slice();
                for line in self.lines() {
                    let (head, tail) = rest.split_at(line.len());
                    line.copy_from_slice(head);
                    rest = tail;
                }
                self.saved = saved;
            }
        }
    }

    fn save(&mut self) {
        let mut saved = std::mem::take(&mut self.saved);
        saved.clear();
        self.lines().for_each(|line| saved.extend_from_slice(line));
        self.saved = saved;
    }

    fn draw(&mut self) -> Option<u32> {
        let [l0, l1, t0, t1, w0, w1, h0, h1, packed] = self.reader.take()?;
        let [left, top, width, height] = [[l0, l1], [t0, t1], [w0, w1], [h0, h1]]
            .map(|pair| usize::from(u16::from_le_bytes(pair)));
        let local = self.reader.colors(packed)?;
        let colors = if local.is_empty() { self.global } else { local };
        let [minimum] = self.reader.take()?;
        if width == 0 || height == 0 || colors.is_empty() || !(2..=8).contains(&minimum) {
            return None;
        }
        self.codes.clear();
        loop {
            let block = self.reader.block()?;
            if block.is_empty() {
                break;
            }
            self.codes.extend_from_slice(block);
        }
        let bits = self.codes.len() * 8;
        self.codes.extend_from_slice(&[0; 8]);
        self.restore();
        let control = std::mem::take(&mut self.control);
        let [across, down] = [self.screen.width, self.screen.height].map(|side| side as usize);
        self.area = [
            left.min(across),
            top.min(down),
            (left + width).min(across),
            (top + height).min(down),
        ];
        self.disposal = match control.disposal {
            2 => Disposal::Background,
            3 => Disposal::Previous,
            _ => Disposal::Keep,
        };
        if let Disposal::Previous = self.disposal {
            self.save();
        }
        let mut palette = [[0_u8; 4]; 256];
        for (entry, &[red, green, blue]) in palette.iter_mut().zip(colors.as_chunks::<3>().0) {
            *entry = [red, green, blue, u8::MAX];
        }
        let limit = colors.len() / 3;
        let passes: &[[usize; 2]] = if packed & 0x40 == 0 {
            &PROGRESSIVE
        } else {
            &INTERLACED
        };
        self.rows.clear();
        self.rows.extend(
            passes
                .iter()
                .flat_map(|&[start, step]| (start..height).step_by(step)),
        );
        let chunk = (CHUNK / width).max(1) * width;
        self.buffer.resize(chunk + SLACK, 0);
        let total = width * height;
        let (rows, screen) = (&self.rows, &mut self.screen);
        let mut sink = Sink {
            buffer: &mut self.buffer,
            chunk,
            room: chunk.min(total),
            filled: 0,
            done: 0,
            total,
            emit: |done: usize, indices: &[u8]| {
                for (line, &row) in indices.chunks(width).zip(&rows[done / width..]) {
                    if usize::from(line.iter().fold(0, |most, &index| most.max(index))) >= limit
                        && line.iter().any(|&index| {
                            usize::from(index) >= limit && Some(index) != control.transparent
                        })
                    {
                        return None;
                    }
                    if top + row < down && left < across {
                        let start = ((top + row) * across + left) * 4;
                        let shown = (across - left).min(line.len());
                        paint(
                            &mut screen.pixels[start..start + shown * 4],
                            &line[..shown],
                            &palette,
                            control.transparent,
                        );
                    }
                }
                Some(())
            },
        };
        expand(&mut self.table, &self.codes, bits, minimum, &mut sink)?;
        let delay = u32::from(control.delay) * 10;
        Some(if delay < 20 { 100 } else { delay })
    }

    fn step(&mut self) -> Option<u32> {
        loop {
            match self.reader.take()? {
                [0x21] => self.extension()?,
                [0x2C] => return self.draw(),
                _ => return None,
            }
        }
    }
}

impl Animation for Frames<'_> {
    fn advance(&mut self) -> Option<Frame<'_>> {
        if let Some(delay) = self.step() {
            Some(Frame {
                image: &self.screen,
                delay,
            })
        } else {
            self.reader.rest = &[];
            None
        }
    }

    fn repeat(&self) -> Repeat {
        self.repeat
    }
}

#[must_use]
pub fn size(data: &[u8]) -> Option<[u32; 2]> {
    let ([w0, w1, h0, h1, ..], _) = descriptor(data)?;
    Some([
        u32::from(u16::from_le_bytes([w0, w1])),
        u32::from(u16::from_le_bytes([h0, h1])),
    ])
}

#[must_use]
pub fn frames(data: &[u8], side: u32) -> Option<Frames<'_>> {
    let ([w0, w1, h0, h1, packed, ..], rest) = descriptor(data)?;
    let [width, height] = [[w0, w1], [h0, h1]].map(|pair| u32::from(u16::from_le_bytes(pair)));
    if !(1..=side).contains(&width) || !(1..=side).contains(&height) {
        return None;
    }
    let mut reader = Reader { rest };
    let global = reader.colors(packed)?;
    Some(Frames {
        blocks: reader,
        reader,
        global,
        screen: Image {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        },
        repeat: Repeat::Times(1),
        control: Control::default(),
        disposal: Disposal::Keep,
        area: [0; 4],
        saved: Vec::new(),
        codes: Vec::new(),
        buffer: Vec::new(),
        rows: Vec::new(),
        table: Table {
            starts: vec![0; TABLE],
            links: vec![0; TABLE],
            lengths: vec![0; TABLE],
        },
    })
}

#[must_use]
pub fn decode(data: &[u8], side: u32) -> Option<Image> {
    let mut frames = frames(data, side)?;
    frames.advance()?;
    Some(frames.screen)
}
