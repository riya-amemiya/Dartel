mod coefficients;
mod decoder;
mod frame;
mod huffman;
mod idct;
mod orient;
mod output;
mod reader;
mod tables;
mod upsample;

use decoder::Decoder;
use frame::Frame;
use orient::{exif, orient};
use output::Space;
use tables::Tables;

use dartel_image::Image;

fn transform(payload: &[u8]) -> Option<u8> {
    payload.strip_prefix(b"Adobe")?.get(6).copied()
}

fn interval(payload: &[u8]) -> Option<usize> {
    let &[high, low] = payload else {
        return None;
    };
    Some(usize::from(u16::from_be_bytes([high, low])))
}

fn segment(data: &[u8], at: usize) -> Option<(u8, &[u8], usize)> {
    let rest = data.get(at..).unwrap_or_default();
    let fills = rest.iter().take_while(|&&byte| byte == 0xFF).count();
    let &marker = rest.get(fills).filter(|_| fills > 0)?;
    let body = at + fills + 1;
    if matches!(marker, 0xD8 | 0xD9) {
        return Some((marker, &[], body));
    }
    let (length, _) = data
        .get(body..)
        .unwrap_or_default()
        .split_first_chunk::<2>()?;
    let end = body + usize::from(u16::from_be_bytes(*length));
    Some((marker, data.get(body + 2..end)?, end))
}

fn rejected(marker: u8) -> bool {
    matches!(marker, 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF)
}

#[must_use]
pub fn size(data: &[u8]) -> Option<[u32; 2]> {
    data.starts_with(&[0xFF, 0xD8]).then_some(())?;
    let (mut at, mut turn) = (2, 1);
    loop {
        let (marker, payload, next) = segment(data, at)?;
        match marker {
            0xC0..=0xC2 => {
                let frame = Frame::parse(marker, payload, u32::MAX)?;
                let [width, height] = [frame.width as u32, frame.height as u32];
                return Some(if turn >= 5 {
                    [height, width]
                } else {
                    [width, height]
                });
            }
            0xE1 => turn = exif(payload).unwrap_or(turn),
            marker if matches!(marker, 0xD9 | 0xDA) || rejected(marker) => return None,
            _ => {}
        }
        at = next;
    }
}

#[must_use]
pub fn decode(data: &[u8], side: u32) -> Option<Image> {
    read(data, side, true)
}

fn read(data: &[u8], side: u32, stream: bool) -> Option<Image> {
    data.starts_with(&[0xFF, 0xD8]).then_some(())?;
    let (mut at, mut turn, mut adobe, mut jfif) = (2, 1, None, false);
    let (mut tables, mut decoder) = (Tables::default(), None);
    loop {
        let (marker, payload, next) = segment(data, at)?;
        at = next;
        match marker {
            0xC0..=0xC2 if decoder.is_none() => {
                decoder = Some(Decoder::new(Frame::parse(marker, payload, side)?, stream));
            }
            0xC4 => tables.huffman(payload)?,
            0xD9 => break,
            0xDA => {
                let decoder = decoder.as_mut()?;
                if decoder.streamed.is_some() {
                    return read(data, side, false);
                }
                let space = Space::new(decoder.frame.parts.len(), adobe, jfif);
                at = decoder.scan(&tables, payload, data, next, space)?;
            }
            0xDB => tables.quantization(payload)?,
            0xDD => tables.interval = interval(payload)?,
            0xE0 => jfif |= payload.starts_with(b"JFIF\0"),
            0xE1 => turn = exif(payload).unwrap_or(turn),
            0xEE => adobe = transform(payload).or(adobe),
            marker if (0xC0..=0xC2).contains(&marker) || rejected(marker) => return None,
            _ => {}
        }
    }
    let decoder = decoder?;
    let space = Space::new(decoder.frame.parts.len(), adobe, jfif);
    if decoder.streamed.is_some_and(|used| used != space) {
        return read(data, side, false);
    }
    Some(orient(decoder.finish(space)?, turn))
}
