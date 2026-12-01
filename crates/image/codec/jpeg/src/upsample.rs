use super::frame::{Frame, Part};

enum Fill {
    Copy,
    Wide,
    Tall,
    Both,
    Block(Vec<usize>),
}

pub(super) struct Line {
    fill: Fill,
    stride: usize,
    width: usize,
    height: usize,
    down: usize,
    tallest: usize,
    out: Vec<u8>,
    sums: Vec<u16>,
}

impl Line {
    pub(super) fn new(frame: &Frame, part: &Part) -> Line {
        let integral =
            frame.across.is_multiple_of(part.across) && frame.down.is_multiple_of(part.down);
        let fill = match (
            integral,
            frame.across / part.across,
            frame.down / part.down,
            part.width > 2,
        ) {
            (true, 1, 1, _) => Fill::Copy,
            (true, 2, 1, true) => Fill::Wide,
            (true, 1, 2, _) => Fill::Tall,
            (true, 2, 2, true) => Fill::Both,
            _ => Fill::Block(
                (0..frame.width)
                    .map(|x| x * part.across / frame.across)
                    .collect(),
            ),
        };
        Line {
            fill,
            stride: part.columns * 8,
            width: part.width,
            height: part.height,
            down: part.down,
            tallest: frame.down,
            out: vec![0; (2 * part.width).max(frame.width)],
            sums: vec![0; part.width],
        }
    }

    pub(super) fn row<'a>(&'a mut self, ring: &'a [u8], y: usize) -> &'a [u8] {
        let (stride, width, tall) = (self.stride, self.width, 8 * self.down);
        let source = |row: usize| &ring[(row / tall % 3 * tall + row % tall) * stride..][..width];
        let near = y / 2;
        let (far, upper) = if y.is_multiple_of(2) {
            (near.saturating_sub(1), true)
        } else {
            ((near + 1).min(self.height - 1), false)
        };
        match &self.fill {
            Fill::Copy => return source(y),
            Fill::Wide => wide(source(y), &mut self.out),
            Fill::Tall => {
                let bias = if upper { 1 } else { 2 };
                for ((out, &near), &far) in self.out.iter_mut().zip(source(near)).zip(source(far)) {
                    *out = ((3 * u16::from(near) + u16::from(far) + bias) >> 2) as u8;
                }
            }
            Fill::Both => {
                for ((sum, &near), &far) in self.sums.iter_mut().zip(source(near)).zip(source(far))
                {
                    *sum = 3 * u16::from(near) + u16::from(far);
                }
                both(&self.sums, &mut self.out);
            }
            Fill::Block(columns) => {
                let line = source(y * self.down / self.tallest);
                for (out, &column) in self.out.iter_mut().zip(columns) {
                    *out = line[column];
                }
            }
        }
        &self.out
    }
}

fn wide(line: &[u8], out: &mut [u8]) {
    let sample = |index: usize| u16::from(line[index]);
    let last = line.len() - 1;
    out[0] = line[0];
    out[1] = ((3 * sample(0) + sample(1) + 2) >> 2) as u8;
    for (pair, window) in out[2..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(line.windows(3))
    {
        let this = 3 * u16::from(window[1]);
        pair[0] = ((this + u16::from(window[0]) + 1) >> 2) as u8;
        pair[1] = ((this + u16::from(window[2]) + 2) >> 2) as u8;
    }
    out[2 * last] = ((3 * sample(last) + sample(last - 1) + 1) >> 2) as u8;
    out[2 * last + 1] = line[last];
}

fn both(sums: &[u16], out: &mut [u8]) {
    let last = sums.len() - 1;
    out[0] = ((4 * sums[0] + 8) >> 4) as u8;
    out[1] = ((3 * sums[0] + sums[1] + 7) >> 4) as u8;
    for (pair, window) in out[2..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(sums.windows(3))
    {
        let this = 3 * window[1];
        pair[0] = ((this + window[0] + 8) >> 4) as u8;
        pair[1] = ((this + window[2] + 7) >> 4) as u8;
    }
    out[2 * last] = ((3 * sums[last] + sums[last - 1] + 8) >> 4) as u8;
    out[2 * last + 1] = ((4 * sums[last] + 7) >> 4) as u8;
}
