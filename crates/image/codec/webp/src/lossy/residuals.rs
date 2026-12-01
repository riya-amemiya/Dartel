use super::boolean::Bool;
use super::{Bands, Block, Context, Quant};
use crate::predict;
use crate::tables::{CATEGORIES, ZIGZAG};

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

pub(super) fn residuals(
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
