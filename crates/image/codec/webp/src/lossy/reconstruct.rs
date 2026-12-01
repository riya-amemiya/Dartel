use super::{Block, Top};
use crate::filter::Planes;
use crate::predict::{self, BPS, U_AT, V_AT, Work, Y_AT};

fn transform(work: &mut Work, coefficients: &[i16], code: u8, at: usize) {
    match code {
        0 => {}
        1 => predict::inverse_dc(coefficients[0], work, at),
        _ => predict::inverse(coefficients, work, at),
    }
}

pub(super) fn reconstruct(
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
