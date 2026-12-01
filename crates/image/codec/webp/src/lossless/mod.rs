mod bits;
mod code;
mod entropy;
mod transform;

use dartel_image::Image;

use bits::Bits;
use code::group;
use entropy::entropy;
use transform::{add, decorrelate, expand, green, predict};

const LITERALS: usize = 256;
const LENGTHS: usize = 24;

enum Transform {
    Predictor(u32, Vec<u32>, usize),
    Color(u32, Vec<u32>, usize),
    Green,
    Index(u32, Vec<u32>, usize),
}

fn subsample(size: usize, shift: u32) -> usize {
    (size + (1 << shift) - 1) >> shift
}

fn stream(bits: &mut Bits<'_>, width: usize, height: usize, top: bool) -> Option<Vec<u32>> {
    let mut transforms = Vec::new();
    let mut packed = width;
    if top {
        let mut seen = 0_u8;
        while bits.take(1) == 1 {
            let kind = bits.take(2);
            if seen & 1 << kind != 0 {
                return None;
            }
            seen |= 1 << kind;
            transforms.push(match kind {
                0 | 1 => {
                    let shift = bits.take(3) as u32 + 2;
                    let data = stream(
                        bits,
                        subsample(packed, shift),
                        subsample(height, shift),
                        false,
                    )?;
                    if kind == 0 {
                        Transform::Predictor(shift, data, packed)
                    } else {
                        Transform::Color(shift, data, packed)
                    }
                }
                2 => Transform::Green,
                _ => {
                    let count = bits.take(8) + 1;
                    let shift = match count {
                        1..=2 => 3,
                        3..=4 => 2,
                        5..=16 => 1,
                        _ => 0,
                    };
                    let colors = stream(bits, count, 1, false)?;
                    let mut palette = vec![0_u32; 256];
                    let mut previous = 0;
                    for (slot, &color) in palette.iter_mut().zip(&colors) {
                        previous = add(color, previous);
                        *slot = previous;
                    }
                    let wide = packed;
                    packed = subsample(packed, shift);
                    Transform::Index(shift, palette, wide)
                }
            });
        }
    }
    let cache = if bits.take(1) == 1 {
        Some(bits.take(4) as u32).filter(|shift| (1..=11).contains(shift))?
    } else {
        0
    };
    let (shift, meta) = if top && bits.take(1) == 1 {
        let shift = bits.take(3) as u32 + 2;
        let image = stream(
            bits,
            subsample(packed, shift),
            subsample(height, shift),
            false,
        )?;
        (
            shift,
            image
                .iter()
                .map(|&pixel| ((pixel >> 8) & 0xFFFF) as usize)
                .collect(),
        )
    } else {
        (31, vec![0])
    };
    let mut slots = vec![usize::MAX; meta.iter().max().map_or(1, |&most| most + 1)];
    for &index in &meta {
        slots[index] = 0;
    }
    let mut groups = Vec::new();
    for slot in &mut slots {
        let group = group(bits, if cache == 0 { 0 } else { 1 << cache })?;
        if *slot == 0 {
            *slot = groups.len();
            groups.push(group);
        }
    }
    let meta: Vec<usize> = meta.iter().map(|&index| slots[index]).collect();
    let mut pixels = entropy(bits, packed, height, cache, &groups, shift, &meta)?;
    for transform in transforms.iter().rev() {
        match transform {
            Transform::Predictor(shift, data, wide) => predict(&mut pixels, *wide, *shift, data),
            Transform::Color(shift, data, wide) => decorrelate(&mut pixels, *wide, *shift, data),
            Transform::Green => green(&mut pixels),
            Transform::Index(shift, palette, wide) => {
                pixels = expand(&pixels, *wide, *shift, palette);
            }
        }
    }
    Some(pixels)
}

pub(super) fn size(data: &[u8]) -> Option<[u32; 2]> {
    let &[0x2F, b0, b1, b2, b3, ..] = data else {
        return None;
    };
    let bits = u32::from_le_bytes([b0, b1, b2, b3]);
    (bits >> 29 == 0).then_some([(bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1])
}

pub(super) fn argb(data: &[u8], width: usize, height: usize) -> Option<Vec<u32>> {
    let mut bits = Bits::new(data);
    stream(&mut bits, width, height, true).filter(|_| !bits.overrun())
}

pub(super) fn decode(data: &[u8], side: u32) -> Option<Image> {
    let [width, height] = size(data).filter(|sides| sides.iter().all(|&length| length <= side))?;
    let pixels = argb(&data[5..], width as usize, height as usize)?;
    Some(Image {
        width,
        height,
        pixels: pixels
            .iter()
            .flat_map(|&pixel| {
                [
                    (pixel >> 16) as u8,
                    (pixel >> 8) as u8,
                    pixel as u8,
                    (pixel >> 24) as u8,
                ]
            })
            .collect(),
    })
}
