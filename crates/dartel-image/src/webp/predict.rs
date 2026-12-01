pub(super) const BPS: usize = 32;
pub(super) const Y_AT: usize = BPS + 8;
pub(super) const U_AT: usize = Y_AT + 17 * BPS;
pub(super) const V_AT: usize = U_AT + 16;
pub(super) const WORK: usize = 26 * BPS;

pub(super) const DC: u8 = 0;
pub(super) const TM: u8 = 1;
pub(super) const VE: u8 = 2;
pub(super) const HE: u8 = 3;
const RD: u8 = 4;
const VR: u8 = 5;
const LD: u8 = 6;
const VL: u8 = 7;
const HD: u8 = 8;

pub(super) type Work = [u8; WORK];

fn avg3(a: u8, b: u8, c: u8) -> u8 {
    ((u16::from(a) + 2 * u16::from(b) + u16::from(c) + 2) >> 2) as u8
}

fn avg2(a: u8, b: u8) -> u8 {
    ((u16::from(a) + u16::from(b) + 1) >> 1) as u8
}

pub(super) fn start(work: &mut Work, below: bool) {
    for row in 1..17 {
        work[row * BPS + 7] = 129;
    }
    for row in 18..26 {
        work[row * BPS + 7] = 129;
        work[row * BPS + 23] = 129;
    }
    if below {
        work[7] = 129;
        work[17 * BPS + 7] = 129;
        work[17 * BPS + 23] = 129;
    } else {
        work[7..28].fill(127);
        work[17 * BPS + 7..17 * BPS + 16].fill(127);
        work[17 * BPS + 23..18 * BPS].fill(127);
    }
}

pub(super) fn shift(work: &mut Work) {
    for row in 0..17 {
        work[row * BPS + 7] = work[row * BPS + 23];
    }
    for row in 17..26 {
        work[row * BPS + 7] = work[row * BPS + 15];
        work[row * BPS + 23] = work[row * BPS + 31];
    }
}

fn fill(work: &mut Work, at: usize, size: usize, value: u8) {
    for row in 0..size {
        work[at + row * BPS..at + row * BPS + size].fill(value);
    }
}

fn true_motion(work: &mut Work, at: usize, size: usize) {
    let corner = i16::from(work[at - BPS - 1]);
    for row in 0..size {
        let start = at + row * BPS;
        let left = i16::from(work[start - 1]) - corner;
        for column in 0..size {
            work[start + column] = (i16::from(work[at - BPS + column]) + left).clamp(0, 255) as u8;
        }
    }
}

pub(super) fn large(work: &mut Work, at: usize, size: usize, mode: u8, edges: [bool; 2]) {
    match mode {
        DC => {
            let [above, beside] = edges;
            let top: u32 = work[at - BPS..at - BPS + size]
                .iter()
                .map(|&value| u32::from(value))
                .sum();
            let left: u32 = (0..size)
                .map(|row| u32::from(work[at + row * BPS - 1]))
                .sum();
            let shift = size.trailing_zeros();
            let value = match (above, beside) {
                (true, true) => (top + left + size as u32) >> (shift + 1),
                (true, false) => (top + (size as u32 >> 1)) >> shift,
                (false, true) => (left + (size as u32 >> 1)) >> shift,
                (false, false) => 128,
            };
            fill(work, at, size, value as u8);
        }
        TM => true_motion(work, at, size),
        VE => {
            for row in 1..=size {
                work.copy_within(at - BPS..at - BPS + size, at + (row - 1) * BPS);
            }
        }
        _ => {
            for row in 0..size {
                let value = work[at + row * BPS - 1];
                work[at + row * BPS..at + row * BPS + size].fill(value);
            }
        }
    }
}

fn put(work: &mut Work, at: usize, rows: [[u8; 4]; 4]) {
    for (row, values) in rows.iter().enumerate() {
        work[at + row * BPS..at + row * BPS + 4].copy_from_slice(values);
    }
}

pub(super) fn small(work: &mut Work, at: usize, mode: u8) {
    let x = work[at - BPS - 1];
    let [a, b, c, d, e, f, g, h] = std::array::from_fn(|index| work[at - BPS + index]);
    let [i, j, k, l] = std::array::from_fn(|row| work[at + row * BPS - 1]);
    let rows = match mode {
        DC => {
            let sum = [a, b, c, d, i, j, k, l]
                .iter()
                .map(|&value| u16::from(value))
                .sum::<u16>();
            [[((sum + 4) >> 3) as u8; 4]; 4]
        }
        TM => return true_motion(work, at, 4),
        VE => [[avg3(x, a, b), avg3(a, b, c), avg3(b, c, d), avg3(c, d, e)]; 4],
        HE => [
            [avg3(x, i, j); 4],
            [avg3(i, j, k); 4],
            [avg3(j, k, l); 4],
            [avg3(k, l, l); 4],
        ],
        RD => {
            let edge = [l, k, j, i, x, a, b, c, d];
            std::array::from_fn(|row| {
                std::array::from_fn(|column| {
                    let index = column + 3 - row;
                    avg3(edge[index], edge[index + 1], edge[index + 2])
                })
            })
        }
        VR => [
            [avg2(x, a), avg2(a, b), avg2(b, c), avg2(c, d)],
            [avg3(i, x, a), avg3(x, a, b), avg3(a, b, c), avg3(b, c, d)],
            [avg3(j, i, x), avg2(x, a), avg2(a, b), avg2(b, c)],
            [avg3(k, j, i), avg3(i, x, a), avg3(x, a, b), avg3(a, b, c)],
        ],
        LD => {
            let edge = [a, b, c, d, e, f, g, h, h];
            std::array::from_fn(|row| {
                std::array::from_fn(|column| {
                    let index = column + row;
                    avg3(edge[index], edge[index + 1], edge[index + 2])
                })
            })
        }
        VL => [
            [avg2(a, b), avg2(b, c), avg2(c, d), avg2(d, e)],
            [avg3(a, b, c), avg3(b, c, d), avg3(c, d, e), avg3(d, e, f)],
            [avg2(b, c), avg2(c, d), avg2(d, e), avg3(e, f, g)],
            [avg3(b, c, d), avg3(c, d, e), avg3(d, e, f), avg3(f, g, h)],
        ],
        HD => [
            [avg2(i, x), avg3(i, x, a), avg3(x, a, b), avg3(a, b, c)],
            [avg2(j, i), avg3(j, i, x), avg2(i, x), avg3(i, x, a)],
            [avg2(k, j), avg3(k, j, i), avg2(j, i), avg3(j, i, x)],
            [avg2(l, k), avg3(l, k, j), avg2(k, j), avg3(k, j, i)],
        ],
        _ => [
            [avg2(i, j), avg3(i, j, k), avg2(j, k), avg3(j, k, l)],
            [avg2(j, k), avg3(j, k, l), avg2(k, l), avg3(k, l, l)],
            [avg2(k, l), avg3(k, l, l), l, l],
            [l; 4],
        ],
    };
    put(work, at, rows);
}

fn near(value: i32) -> i32 {
    ((i64::from(value) * 20_091) >> 16) as i32 + value
}

fn far(value: i32) -> i32 {
    ((i64::from(value) * 35_468) >> 16) as i32
}

pub(super) fn inverse(coefficients: &[i16], work: &mut Work, at: usize) {
    let mut columns = [[0_i32; 4]; 4];
    for (index, column) in columns.iter_mut().enumerate() {
        let [c0, c4, c8, c12] = [0, 4, 8, 12].map(|row| i32::from(coefficients[row + index]));
        let a = c0 + c8;
        let b = c0 - c8;
        let c = far(c4) - near(c12);
        let d = near(c4) + far(c12);
        *column = [a + d, b + c, b - c, a - d];
    }
    for row in 0..4 {
        let dc = columns[0][row] + 4;
        let a = dc + columns[2][row];
        let b = dc - columns[2][row];
        let c = far(columns[1][row]) - near(columns[3][row]);
        let d = near(columns[1][row]) + far(columns[3][row]);
        let start = at + row * BPS;
        for (pixel, value) in work[start..start + 4]
            .iter_mut()
            .zip([a + d, b + c, b - c, a - d])
        {
            *pixel = (i32::from(*pixel) + (value >> 3)).clamp(0, 255) as u8;
        }
    }
}

pub(super) fn inverse_dc(dc: i16, work: &mut Work, at: usize) {
    let value = (i32::from(dc) + 4) >> 3;
    for row in 0..4 {
        for pixel in &mut work[at + row * BPS..at + row * BPS + 4] {
            *pixel = (i32::from(*pixel) + value).clamp(0, 255) as u8;
        }
    }
}

pub(super) fn walsh(input: &[i16; 16], output: &mut [i16]) {
    let mut middle = [0_i32; 16];
    for index in 0..4 {
        let [i0, i4, i8, i12] = [0, 4, 8, 12].map(|row| i32::from(input[row + index]));
        let a0 = i0 + i12;
        let a1 = i4 + i8;
        let a2 = i4 - i8;
        let a3 = i0 - i12;
        middle[index] = a0 + a1;
        middle[8 + index] = a0 - a1;
        middle[4 + index] = a3 + a2;
        middle[12 + index] = a3 - a2;
    }
    for (row, values) in middle.as_chunks::<4>().0.iter().enumerate() {
        let dc = values[0] + 3;
        let a0 = dc + values[3];
        let a1 = values[1] + values[2];
        let a2 = values[1] - values[2];
        let a3 = dc - values[3];
        for (column, value) in [a0 + a1, a3 + a2, a0 - a1, a3 - a2].into_iter().enumerate() {
            output[(row * 4 + column) * 16] = (value >> 3) as i16;
        }
    }
}
