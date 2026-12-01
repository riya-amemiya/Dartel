use std::array::from_fn;

use super::alpha;
use super::filter::{self, Planes, Strength};
use super::predict::{self, BPS, DC, HE, TM, U_AT, V_AT, VE, WORK, Work, Y_AT};
use super::tables::{AC, BANDS, CATEGORIES, COEFFICIENTS, MODES, UPDATES, ZIGZAG};
use super::yuv::Output;
use dartel_image::Image;

const TREE: [i8; 18] = [
    0, 1, -1, 2, -2, 3, 4, 6, -3, 5, -4, -5, -6, 7, -7, 8, -8, -9,
];

type Bands = [[[u8; 11]; 3]; 17];

struct Bool<'a> {
    data: &'a [u8],
    at: usize,
    value: u64,
    bits: i32,
    range: u32,
    eof: bool,
}

impl<'a> Bool<'a> {
    fn new(data: &'a [u8]) -> Bool<'a> {
        let mut reader = Bool {
            data,
            at: 0,
            value: 0,
            bits: -8,
            range: 254,
            eof: false,
        };
        reader.load();
        reader
    }

    fn load(&mut self) {
        if let Some(word) = self.data.get(self.at..).and_then(<[u8]>::first_chunk::<8>) {
            self.value = u64::from_be_bytes(*word) >> 8 | self.value << 56;
            self.at += 7;
            self.bits += 56;
        } else if let Some(&byte) = self.data.get(self.at) {
            self.value = self.value << 8 | u64::from(byte);
            self.at += 1;
            self.bits += 8;
        } else if self.eof {
            self.bits = 0;
        } else {
            self.value <<= 8;
            self.bits += 8;
            self.eof = true;
        }
    }

    #[inline]
    fn bit(&mut self, probability: u8) -> bool {
        if self.bits < 0 {
            self.load();
        }
        let split = (self.range * u32::from(probability)) >> 8;
        let bit = (self.value >> self.bits) as u32 > split;
        let range = if bit {
            self.value -= u64::from(split + 1) << self.bits;
            self.range - split
        } else {
            split + 1
        };
        let shift = range.leading_zeros() - 24;
        self.range = (range << shift) - 1;
        self.bits -= shift as i32;
        bit
    }

    #[inline]
    fn sign(&mut self, value: i32) -> i32 {
        if self.bits < 0 {
            self.load();
        }
        let split = self.range >> 1;
        let mask = (split.wrapping_sub((self.value >> self.bits) as u32) as i32) >> 31;
        self.value -= u64::from((split + 1) & mask as u32) << self.bits;
        self.bits -= 1;
        self.range = self.range.wrapping_add(mask as u32) | 1;
        (value ^ mask) - mask
    }

    fn flag(&mut self) -> bool {
        self.bit(128)
    }

    fn take(&mut self, bits: u32) -> u32 {
        (0..bits).fold(0, |value, _| value << 1 | u32::from(self.flag()))
    }

    fn signed(&mut self, bits: u32) -> i32 {
        let value = self.take(bits) as i32;
        if self.flag() { -value } else { value }
    }

    fn optional(&mut self, bits: u32) -> i32 {
        if self.flag() { self.signed(bits) } else { 0 }
    }
}

#[derive(Clone, Copy)]
struct Quant {
    luma: [i32; 2],
    second: [i32; 2],
    chroma: [i32; 2],
}

#[derive(Clone, Copy, Default)]
struct Block {
    segment: usize,
    skip: bool,
    small: bool,
    modes: [u8; 16],
    chroma: u8,
}

#[derive(Clone, Copy, Default)]
struct Context {
    luma: [bool; 4],
    chroma: [[bool; 2]; 2],
    dc: bool,
}

impl Context {
    fn clear(&mut self, small: bool) {
        self.luma = [false; 4];
        self.chroma = [[false; 2]; 2];
        self.dc &= small;
    }
}

struct Top {
    luma: Vec<u8>,
    blue: Vec<u8>,
    red: Vec<u8>,
    modes: Vec<u8>,
    contexts: Vec<Context>,
}

struct Frame<'a> {
    width: usize,
    height: usize,
    first: Bool<'a>,
    parts: Vec<Bool<'a>>,
    bands: [Bands; 4],
    skip: Option<u8>,
    tree: Option<[u8; 3]>,
    quants: [Quant; 4],
    strengths: [[Strength; 2]; 4],
    filter: u8,
}

fn quant(base: i32, deltas: [i32; 5]) -> Quant {
    let dc = |value: i32, top: i32| i32::from(super::tables::DC[value.clamp(0, top) as usize]);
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

pub(super) fn size(data: &[u8]) -> Option<[u32; 2]> {
    let &[_, _, _, 0x9D, 0x01, 0x2A, w0, w1, h0, h1, ..] = data else {
        return None;
    };
    Some([[w0, w1], [h0, h1]].map(|bytes| u32::from(u16::from_le_bytes(bytes) & 0x3FFF)))
}

impl<'a> Frame<'a> {
    fn parse(data: &'a [u8], side: u32) -> Option<Frame<'a>> {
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

    fn block(&mut self, top: &mut [u8], left: &mut [u8; 4]) -> Block {
        let bits = &mut self.first;
        let segment = match self.tree {
            Some(tree) if bits.bit(tree[0]) => 2 + usize::from(bits.bit(tree[2])),
            Some(tree) => usize::from(bits.bit(tree[1])),
            None => 0,
        };
        let skip = self.skip.is_some_and(|probability| bits.bit(probability));
        let small = !bits.bit(145);
        let mut modes = [DC; 16];
        if small {
            for (row, left) in left.iter_mut().enumerate() {
                let mut mode = *left;
                for (column, above) in top.iter_mut().enumerate() {
                    let probabilities =
                        &MODES[(usize::from(*above) * 10 + usize::from(mode)) * 9..][..9];
                    let mut node = TREE[usize::from(bits.bit(probabilities[0]))];
                    while node > 0 {
                        node = TREE[2 * node as usize
                            + usize::from(bits.bit(probabilities[node as usize]))];
                    }
                    mode = (-node) as u8;
                    *above = mode;
                    modes[row * 4 + column] = mode;
                }
                *left = mode;
            }
        } else {
            let mode = if bits.bit(156) {
                if bits.bit(128) { TM } else { HE }
            } else if bits.bit(163) {
                VE
            } else {
                DC
            };
            top.fill(mode);
            left.fill(mode);
            modes[0] = mode;
        }
        let chroma = if !bits.bit(142) {
            DC
        } else if !bits.bit(114) {
            VE
        } else if bits.bit(183) {
            TM
        } else {
            HE
        };
        Block {
            segment,
            skip,
            small,
            modes,
            chroma,
        }
    }

    fn planes(mut self, output: &mut Output<'_>) -> Option<()> {
        let columns = self.width.div_ceil(16);
        let rows = self.height.div_ceil(16);
        let stride = columns * 16;
        let mut planes = Planes {
            luma: vec![0; stride * rows * 16],
            blue: vec![0; stride / 2 * rows * 8],
            red: vec![0; stride / 2 * rows * 8],
            stride,
        };
        let mut top = Top {
            luma: vec![0; stride],
            blue: vec![0; stride / 2],
            red: vec![0; stride / 2],
            modes: vec![DC; columns * 4],
            contexts: vec![Context::default(); columns],
        };
        let mut blocks = vec![Block::default(); columns];
        let mut strengths = vec![Strength::default(); columns];
        let mut work = [0_u8; WORK];
        let mut coefficients = [0_i16; 384];
        for row in 0..rows {
            let mut left = [DC; 4];
            for (block, modes) in blocks.iter_mut().zip(top.modes.as_chunks_mut::<4>().0) {
                *block = self.block(modes, &mut left);
            }
            if self.first.eof {
                return None;
            }
            let count = self.parts.len();
            let part = &mut self.parts[row & (count - 1)];
            let mut context = Context::default();
            predict::start(&mut work, row > 0);
            for (column, block) in blocks.iter().enumerate() {
                let codes = if block.skip {
                    context.clear(block.small);
                    top.contexts[column].clear(block.small);
                    [0; 24]
                } else {
                    residuals(
                        part,
                        &self.bands,
                        block,
                        &self.quants[block.segment],
                        [&mut top.contexts[column], &mut context],
                        &mut coefficients,
                    )
                };
                if part.eof {
                    return None;
                }
                let strength = self.strengths[block.segment][usize::from(block.small)];
                strengths[column] = Strength {
                    inner: strength.inner || codes.iter().any(|&code| code != 0),
                    ..strength
                };
                if column > 0 {
                    predict::shift(&mut work);
                }
                reconstruct(
                    &mut work,
                    block,
                    &coefficients,
                    codes,
                    [column, row, columns, rows],
                    &mut top,
                    &mut planes,
                );
            }
            if self.filter > 0 {
                filter::row(&mut planes, &strengths, row, self.filter == 1);
            }
            output.rows(
                &planes,
                if row + 1 == rows {
                    self.height
                } else {
                    (row + 1) * 16 - 7
                },
            );
        }
        Some(())
    }
}

fn large(bits: &mut Bool<'_>, probability: &[u8; 11]) -> i32 {
    if !bits.bit(probability[3]) {
        if bits.bit(probability[4]) {
            3 + i32::from(bits.bit(probability[5]))
        } else {
            2
        }
    } else if !bits.bit(probability[6]) {
        if bits.bit(probability[7]) {
            7 + 2 * i32::from(bits.bit(165)) + i32::from(bits.bit(145))
        } else {
            5 + i32::from(bits.bit(159))
        }
    } else {
        let high = usize::from(bits.bit(probability[8]));
        let low = usize::from(bits.bit(probability[9 + high]));
        let category = 2 * high + low;
        CATEGORIES[category].iter().fold(0, |value, &probability| {
            2 * value + i32::from(bits.bit(probability))
        }) + 3
            + (8 << category)
    }
}

fn coefficients(
    bits: &mut Bool<'_>,
    bands: &Bands,
    context: usize,
    factors: [i32; 2],
    first: usize,
    out: &mut [i16],
) -> usize {
    let mut probability = &bands[first][context];
    let mut index = first;
    while index < 16 {
        if !bits.bit(probability[0]) {
            return index;
        }
        while !bits.bit(probability[1]) {
            index += 1;
            if index == 16 {
                return 16;
            }
            probability = &bands[index][0];
        }
        let next = &bands[index + 1];
        let value = if bits.bit(probability[2]) {
            let value = large(bits, probability);
            probability = &next[2];
            value
        } else {
            probability = &next[1];
            1
        };
        let value = bits.sign(value);
        out[ZIGZAG[index]] = (value * factors[usize::from(index > 0)]) as i16;
        index += 1;
    }
    16
}

fn code(count: usize, dc: i16) -> u8 {
    if count > 1 { 2 } else { u8::from(dc != 0) }
}

fn residuals(
    bits: &mut Bool<'_>,
    bands: &[Bands; 4],
    block: &Block,
    quant: &Quant,
    [above, beside]: [&mut Context; 2],
    out: &mut [i16; 384],
) -> [u8; 24] {
    out.fill(0);
    let mut codes = [0; 24];
    let (first, kind) = if block.small {
        (0, 3)
    } else {
        let mut dc = [0_i16; 16];
        let count = coefficients(
            bits,
            &bands[1],
            usize::from(above.dc) + usize::from(beside.dc),
            quant.second,
            0,
            &mut dc,
        );
        above.dc = count > 0;
        beside.dc = count > 0;
        if count > 1 {
            predict::walsh(&dc, out);
        } else {
            let value = ((i32::from(dc[0]) + 3) >> 3) as i16;
            for block in out[..256].as_chunks_mut::<16>().0 {
                block[0] = value;
            }
        }
        (1, 0)
    };
    for (index, (block, code_slot)) in out[..256]
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .zip(&mut codes[..16])
        .enumerate()
    {
        let (row, column) = (index >> 2, index & 3);
        let count = coefficients(
            bits,
            &bands[kind],
            usize::from(above.luma[column]) + usize::from(beside.luma[row]),
            quant.luma,
            first,
            block,
        );
        above.luma[column] = count > first;
        beside.luma[row] = count > first;
        *code_slot = code(count, block[0]);
    }
    for (index, (block, code_slot)) in out[256..]
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .zip(&mut codes[16..])
        .enumerate()
    {
        let (plane, row, column) = (index >> 2, (index >> 1) & 1, index & 1);
        let count = coefficients(
            bits,
            &bands[2],
            usize::from(above.chroma[plane][column]) + usize::from(beside.chroma[plane][row]),
            quant.chroma,
            0,
            block,
        );
        above.chroma[plane][column] = count > 0;
        beside.chroma[plane][row] = count > 0;
        *code_slot = code(count, block[0]);
    }
    codes
}

fn transform(work: &mut Work, coefficients: &[i16], code: u8, at: usize) {
    match code {
        0 => {}
        1 => predict::inverse_dc(coefficients[0], work, at),
        _ => predict::inverse(coefficients, work, at),
    }
}

fn reconstruct(
    work: &mut Work,
    block: &Block,
    coefficients: &[i16; 384],
    codes: [u8; 24],
    [column, row, columns, rows]: [usize; 4],
    top: &mut Top,
    planes: &mut Planes,
) {
    let stride = planes.stride;
    let half = stride / 2;
    if row > 0 {
        work[Y_AT - BPS..Y_AT - BPS + 16].copy_from_slice(&top.luma[column * 16..column * 16 + 16]);
        work[U_AT - BPS..U_AT - BPS + 8].copy_from_slice(&top.blue[column * 8..column * 8 + 8]);
        work[V_AT - BPS..V_AT - BPS + 8].copy_from_slice(&top.red[column * 8..column * 8 + 8]);
    }
    let blocks = coefficients.as_chunks::<16>().0.iter().zip(codes);
    if block.small {
        if row > 0 {
            let right = &mut work[Y_AT - BPS + 16..Y_AT - BPS + 20];
            if column + 1 < columns {
                right.copy_from_slice(&top.luma[column * 16 + 16..column * 16 + 20]);
            } else {
                right.fill(top.luma[column * 16 + 15]);
            }
        }
        for line in [4, 8, 12] {
            work.copy_within(
                Y_AT - BPS + 16..Y_AT - BPS + 20,
                Y_AT + (line - 1) * BPS + 16,
            );
        }
        for (index, ((data, code), &mode)) in blocks.clone().take(16).zip(&block.modes).enumerate()
        {
            let at = Y_AT + (index & 3) * 4 + (index >> 2) * 4 * BPS;
            predict::small(work, at, mode);
            transform(work, data, code, at);
        }
    } else {
        predict::large(work, Y_AT, 16, block.modes[0], [row > 0, column > 0]);
        for (index, (data, code)) in blocks.clone().take(16).enumerate() {
            transform(
                work,
                data,
                code,
                Y_AT + (index & 3) * 4 + (index >> 2) * 4 * BPS,
            );
        }
    }
    for (plane, at) in [U_AT, V_AT].into_iter().enumerate() {
        predict::large(work, at, 8, block.chroma, [row > 0, column > 0]);
        for (index, (data, code)) in blocks.clone().skip(16 + plane * 4).take(4).enumerate() {
            transform(
                work,
                data,
                code,
                at + (index & 1) * 4 + (index >> 1) * 4 * BPS,
            );
        }
    }
    for line in 0..16 {
        let start = (row * 16 + line) * stride + column * 16;
        planes.luma[start..start + 16]
            .copy_from_slice(&work[Y_AT + line * BPS..Y_AT + line * BPS + 16]);
    }
    for line in 0..8 {
        let start = (row * 8 + line) * half + column * 8;
        planes.blue[start..start + 8]
            .copy_from_slice(&work[U_AT + line * BPS..U_AT + line * BPS + 8]);
        planes.red[start..start + 8]
            .copy_from_slice(&work[V_AT + line * BPS..V_AT + line * BPS + 8]);
    }
    if row + 1 < rows {
        top.luma[column * 16..column * 16 + 16]
            .copy_from_slice(&work[Y_AT + 15 * BPS..Y_AT + 15 * BPS + 16]);
        top.blue[column * 8..column * 8 + 8]
            .copy_from_slice(&work[U_AT + 7 * BPS..U_AT + 7 * BPS + 8]);
        top.red[column * 8..column * 8 + 8]
            .copy_from_slice(&work[V_AT + 7 * BPS..V_AT + 7 * BPS + 8]);
    }
}

pub(super) fn decode(data: &[u8], transparency: Option<&[u8]>, side: u32) -> Option<Image> {
    let frame = Frame::parse(data, side)?;
    let (width, height) = (frame.width, frame.height);
    let opacity = match transparency {
        Some(chunk) => Some(alpha::decode(chunk, width, height)?),
        None => None,
    };
    let mut output = Output::new(width, height, opacity.as_deref());
    frame.planes(&mut output)?;
    Some(Image {
        width: width as u32,
        height: height as u32,
        pixels: output.pixels,
    })
}
