mod alpha;
mod filter;
mod lossless;
mod lossy;
mod predict;
mod tables;
mod yuv;

use dartel_image::{Animation, Frame, Image, Repeat};

const ANIMATION: u8 = 0x02;

fn riff(data: &[u8]) -> Option<&[u8]> {
    let (head, rest) = data.split_first_chunk::<12>()?;
    let [
        b'R',
        b'I',
        b'F',
        b'F',
        s0,
        s1,
        s2,
        s3,
        b'W',
        b'E',
        b'B',
        b'P',
    ] = *head
    else {
        return None;
    };
    rest.get(..(u32::from_le_bytes([s0, s1, s2, s3]) as usize).checked_sub(4)?)
}

fn chunk(data: &[u8]) -> Option<([u8; 4], &[u8], &[u8])> {
    let (kind, rest) = data.split_first_chunk::<4>()?;
    let (size, rest) = rest.split_first_chunk::<4>()?;
    let (payload, rest) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
    Some((
        *kind,
        payload,
        rest.get(payload.len() & 1..).unwrap_or_default(),
    ))
}

fn u24(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0])
}

fn canvas(payload: &[u8]) -> Option<(u8, [u32; 2])> {
    let &[flags, _, _, _, w0, w1, w2, h0, h1, h2, ..] = payload else {
        return None;
    };
    Some((flags, [u24(&[w0, w1, w2]) + 1, u24(&[h0, h1, h2]) + 1]))
}

fn frame(mut chunks: &[u8], side: u32) -> Option<(Image, bool)> {
    let mut transparency = None;
    loop {
        let (kind, payload, rest) = chunk(chunks)?;
        match &kind {
            b"ALPH" => transparency = Some(payload),
            b"VP8 " => {
                return lossy::decode(payload, transparency, side)
                    .map(|image| (image, transparency.is_some()));
            }
            b"VP8L" => {
                return lossless::decode(payload, side)
                    .map(|image| (image, payload[4] & 0x10 != 0));
            }
            _ => {}
        }
        chunks = rest;
    }
}

fn delay(milliseconds: u32) -> u32 {
    if milliseconds < 20 { 100 } else { milliseconds }
}

fn blend(pixel: &mut [u8; 4], under: [u8; 4]) {
    let alpha = u32::from(pixel[3]);
    if alpha == 0 {
        *pixel = under;
        return;
    }
    let below = (u32::from(under[3]) * (256 - alpha)) >> 8;
    let total = alpha + below;
    let scale = (1 << 24) / total;
    for (channel, &other) in pixel[..3].iter_mut().zip(&under[..3]) {
        *channel = (((u32::from(*channel) * alpha + u32::from(other) * below) * scale) >> 24) as u8;
    }
    pixel[3] = total as u8;
}

#[derive(Clone, Copy)]
struct Placement {
    area: [usize; 4],
    dispose: bool,
    key: bool,
}

enum Source<'a> {
    Still(&'a [u8], Option<[u32; 2]>, u32),
    Animated(&'a [u8]),
    Ended,
}

pub struct Frames<'a> {
    source: Source<'a>,
    animation: Option<&'a [u8]>,
    screen: Image,
    disposed: Vec<u8>,
    last: Option<Placement>,
    repeat: Repeat,
}

impl<'a> Frames<'a> {
    #[must_use]
    pub fn count(&self) -> usize {
        self.animation.map_or(1, |mut chunks| {
            std::iter::from_fn(|| {
                let (kind, _, rest) = chunk(chunks)?;
                chunks = rest;
                Some(&kind == b"ANMF")
            })
            .filter(|&animated| animated)
            .count()
        })
    }

    fn still(&mut self, chunks: &[u8], sides: Option<[u32; 2]>, side: u32) -> Option<u32> {
        let (image, _) = frame(chunks, side)
            .filter(|(image, _)| sides.is_none_or(|sides| sides == [image.width, image.height]))?;
        self.screen = image;
        Some(delay(0))
    }

    fn animated(&mut self, mut chunks: &'a [u8]) -> Option<u32> {
        let payload = loop {
            let (kind, payload, rest) = chunk(chunks)?;
            chunks = rest;
            if &kind == b"ANMF" {
                break payload;
            }
        };
        let following = chunks;
        let (head, chunks) = payload.split_first_chunk::<16>()?;
        let [left, top] = [&head[..3], &head[3..6]].map(|bytes| u24(bytes) as usize * 2);
        let [width, height] = [self.screen.width, self.screen.height].map(|side| side as usize);
        let (image, translucent) = frame(chunks, width.max(height) as u32)?;
        let [across, down] = [image.width, image.height].map(|side| side as usize);
        if left + across > width || top + down > height {
            return None;
        }
        let blending = head[15] & 2 == 0;
        let full = |area: [usize; 4]| area[2] == width && area[3] == height;
        let area = [left, top, across, down];
        let key = self.last.is_none_or(|last| {
            ((!translucent || !blending) && full(area))
                || (last.dispose && (full(last.area) || last.key))
        });
        if key {
            self.screen.pixels.fill(0);
        } else {
            self.screen.pixels.copy_from_slice(&self.disposed);
        }
        let stride = width * 4;
        for (row, line) in image.pixels.chunks_exact(across * 4).enumerate() {
            let start = (top + row) * stride + left * 4;
            self.screen.pixels[start..start + line.len()].copy_from_slice(line);
        }
        if let Some(last) = self.last.filter(|_| blending && !key) {
            let [kept_left, kept_top, kept_across, kept_down] = last.area;
            for row in top..top + down {
                let spared = last.dispose && (kept_top..kept_top + kept_down).contains(&row);
                let span = row * stride + left * 4..row * stride + (left + across) * 4;
                for (column, (pixel, under)) in self.screen.pixels[span.clone()]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(self.disposed[span].as_chunks::<4>().0)
                    .enumerate()
                {
                    if pixel[3] != u8::MAX
                        && !(spared
                            && (kept_left..kept_left + kept_across).contains(&(left + column)))
                    {
                        blend(pixel, *under);
                    }
                }
            }
        }
        let dispose = head[15] & 1 == 1;
        self.disposed.clone_from(&self.screen.pixels);
        if dispose {
            for row in top..top + down {
                self.disposed[row * stride + left * 4..row * stride + (left + across) * 4].fill(0);
            }
        }
        self.last = Some(Placement { area, dispose, key });
        self.source = Source::Animated(following);
        Some(delay(u24(&head[12..15])))
    }
}

impl Animation for Frames<'_> {
    fn advance(&mut self) -> Option<Frame<'_>> {
        let step = match std::mem::replace(&mut self.source, Source::Ended) {
            Source::Still(chunks, sides, side) => self.still(chunks, sides, side),
            Source::Animated(chunks) => self.animated(chunks),
            Source::Ended => None,
        };
        step.map(|delay| Frame {
            image: &self.screen,
            delay,
        })
    }

    fn repeat(&self) -> Repeat {
        self.repeat
    }
}

#[must_use]
pub fn size(data: &[u8]) -> Option<[u32; 2]> {
    let rest = data
        .strip_prefix(b"RIFF")?
        .get(4..)?
        .strip_prefix(b"WEBP")?;
    let (kind, rest) = rest.split_first_chunk::<4>()?;
    let payload = rest.get(4..)?;
    match kind {
        b"VP8 " => lossy::size(payload),
        b"VP8L" => lossless::size(payload),
        b"VP8X" => canvas(payload).map(|(_, sides)| sides),
        _ => None,
    }
}

fn looping(mut chunks: &[u8]) -> Option<(Repeat, &[u8])> {
    loop {
        let (kind, payload, rest) = chunk(chunks)?;
        chunks = rest;
        match &kind {
            b"ANIM" => {
                let &[_, _, _, _, low, high, ..] = payload else {
                    return None;
                };
                let repeat = match u16::from_le_bytes([low, high]) {
                    0 => Repeat::Forever,
                    count => Repeat::Times(u32::from(count)),
                };
                return Some((repeat, chunks));
            }
            b"ANMF" => return None,
            _ => {}
        }
    }
}

#[must_use]
pub fn frames(data: &[u8], side: u32) -> Option<Frames<'_>> {
    let body = riff(data)?;
    let (kind, payload, rest) = chunk(body)?;
    let (source, animation, [width, height], repeat) = match &kind {
        b"VP8 " | b"VP8L" => (
            Source::Still(body, None, side),
            None,
            [0, 0],
            Repeat::Times(1),
        ),
        b"VP8X" => {
            let (flags, sides) = canvas(payload).filter(|_| payload.len() == 10)?;
            if sides.iter().any(|&length| length > side) {
                return None;
            }
            if flags & ANIMATION == 0 {
                (
                    Source::Still(rest, Some(sides), side),
                    None,
                    [0, 0],
                    Repeat::Times(1),
                )
            } else {
                let (repeat, chunks) = looping(rest)?;
                (Source::Animated(chunks), Some(chunks), sides, repeat)
            }
        }
        _ => return None,
    };
    Some(Frames {
        source,
        animation,
        screen: Image {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        },
        disposed: Vec::new(),
        last: None,
        repeat,
    })
}

#[must_use]
pub fn decode(data: &[u8], side: u32) -> Option<Image> {
    let mut frames = frames(data, side)?;
    frames.advance()?;
    Some(frames.screen)
}
