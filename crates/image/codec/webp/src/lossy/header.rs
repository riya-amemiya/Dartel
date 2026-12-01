use std::array::from_fn;

use super::boolean::Bool;
use super::{Frame, Quant, size};
use crate::filter::Strength;
use crate::tables::{AC, BANDS, COEFFICIENTS, UPDATES};

fn quant(base: i32, deltas: [i32; 5]) -> Quant {
    let dc = |value: i32, top: i32| i32::from(crate::tables::DC[value.clamp(0, top) as usize]);
    let ac = |value: i32| i32::from(AC[value.clamp(0, 127) as usize]);
    Quant {
        luma: [dc(base + deltas[0], 127), ac(base)],
        second: [
            dc(base + deltas[1], 127) * 2,
            ((ac(base + deltas[2]) * 101_581) >> 16).max(8),
        ],
        chroma: [dc(base + deltas[3], 117), ac(base + deltas[4])],
    }
}

fn strength(level: i32, sharpness: i32, small: bool) -> Strength {
    let level = level.clamp(0, 63);
    if level == 0 {
        return Strength::default();
    }
    let interior = if sharpness > 0 {
        (level >> if sharpness > 4 { 2 } else { 1 }).min(9 - sharpness)
    } else {
        level
    }
    .max(1);
    Strength {
        limit: 2 * level + interior,
        interior,
        variance: i32::from(level >= 40) + i32::from(level >= 15),
        inner: small,
    }
}

impl<'a> Frame<'a> {
    pub(super) fn parse(data: &'a [u8], side: u32) -> Option<Frame<'a>> {
        let [width, height] = size(data)?;
        let tag = u32::from_le_bytes([data[0], data[1], data[2], 0]);
        let first = (tag >> 5) as usize;
        if tag & 1 != 0
            || (tag >> 1) & 7 > 3
            || tag & 0x10 == 0
            || first >= data.len()
            || !(1..=side).contains(&width)
            || !(1..=side).contains(&height)
        {
            return None;
        }
        let (head, rest) = data[10..].split_at_checked(first)?;
        let mut bits = Bool::new(head);
        bits.take(2);
        let segmented = bits.flag();
        let mut tree = None;
        let mut absolute = true;
        let mut quantizers = [0; 4];
        let mut levels = [0; 4];
        if segmented {
            let update = bits.flag();
            if bits.flag() {
                absolute = bits.flag();
                quantizers = from_fn(|_| bits.optional(7));
                levels = from_fn(|_| bits.optional(6));
            }
            if update {
                tree = Some(from_fn(
                    |_| {
                        if bits.flag() { bits.take(8) as u8 } else { 255 }
                    },
                ));
            }
        }
        if bits.eof {
            return None;
        }
        let simple = bits.flag();
        let level = bits.take(6) as i32;
        let sharpness = bits.take(3) as i32;
        let adjust = bits.flag();
        let mut deltas = [0; 2];
        if adjust && bits.flag() {
            let references: [i32; 4] = from_fn(|_| bits.optional(6));
            let modes: [i32; 4] = from_fn(|_| bits.optional(6));
            deltas = [references[0], modes[0]];
        }
        if bits.eof {
            return None;
        }
        let count = 1_usize << bits.take(2);
        let (sizes, mut rest) = rest.split_at_checked(3 * (count - 1))?;
        let mut parts = Vec::with_capacity(count);
        for &[s0, s1, s2] in sizes.as_chunks::<3>().0 {
            let length = (u32::from_le_bytes([s0, s1, s2, 0]) as usize).min(rest.len());
            let (part, tail) = rest.split_at(length);
            parts.push(Bool::new(part));
            rest = tail;
        }
        if rest.is_empty() {
            return None;
        }
        parts.push(Bool::new(rest));
        let base = bits.take(7) as i32;
        let offsets: [i32; 5] = from_fn(|_| bits.optional(4));
        let quants = from_fn(|segment| {
            quant(
                if segmented {
                    quantizers[segment] + if absolute { 0 } else { base }
                } else {
                    base
                },
                offsets,
            )
        });
        bits.flag();
        let mut bands = [[[[0_u8; 11]; 3]; 8]; 4];
        for ((slot, &update), &default) in bands
            .iter_mut()
            .flatten()
            .flatten()
            .flatten()
            .zip(&UPDATES)
            .zip(&COEFFICIENTS)
        {
            *slot = if bits.bit(update) {
                bits.take(8) as u8
            } else {
                default
            };
        }
        let skip = bits.flag().then(|| bits.take(8) as u8);
        let strengths = from_fn(|segment| {
            let base = if segmented {
                levels[segment] + if absolute { 0 } else { level }
            } else {
                level
            };
            from_fn(|small| {
                let level = if adjust {
                    base + deltas[0] + if small == 1 { deltas[1] } else { 0 }
                } else {
                    base
                };
                strength(level, sharpness, small == 1)
            })
        });
        Some(Frame {
            width: width as usize,
            height: height as usize,
            first: bits,
            parts,
            bands: bands.map(|bands| BANDS.map(|band| bands[band])),
            skip,
            tree,
            quants,
            strengths,
            filter: if level == 0 {
                0
            } else if simple {
                1
            } else {
                2
            },
        })
    }
}
