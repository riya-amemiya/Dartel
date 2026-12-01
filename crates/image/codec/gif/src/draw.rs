use super::lzw::{Sink, expand};
use super::{Disposal, Frames, SLACK};

const CHUNK: usize = 1 << 16;
const INTERLACED: [[usize; 2]; 4] = [[0, 8], [4, 8], [2, 4], [1, 2]];
const PROGRESSIVE: [[usize; 2]; 1] = [[0, 1]];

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

impl Frames<'_> {
    pub(super) fn draw(&mut self) -> Option<u32> {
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
}
