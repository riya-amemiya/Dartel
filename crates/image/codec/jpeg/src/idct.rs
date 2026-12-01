use std::array;
use std::num::Wrapping;

fn pass(x: [Wrapping<i32>; 8]) -> [Wrapping<i32>; 8] {
    let z1 = (x[2] + x[6]) * Wrapping(4433);
    let even2 = z1 - x[6] * Wrapping(15_137);
    let even3 = z1 + x[2] * Wrapping(6270);
    let (even0, even1) = ((x[0] + x[4]) << 13, (x[0] - x[4]) << 13);
    let (t10, t13, t11, t12) = (even0 + even3, even0 - even3, even1 + even2, even1 - even2);
    let (o0, o1, o2, o3) = (x[7], x[5], x[3], x[1]);
    let z5 = (o0 + o1 + o2 + o3) * Wrapping(9633);
    let z1 = (o0 + o3) * Wrapping(-7373);
    let z2 = (o1 + o2) * Wrapping(-20_995);
    let z3 = (o0 + o2) * Wrapping(-16_069) + z5;
    let z4 = (o1 + o3) * Wrapping(-3196) + z5;
    let p0 = o0 * Wrapping(2446) + z1 + z3;
    let p1 = o1 * Wrapping(16_819) + z2 + z4;
    let p2 = o2 * Wrapping(25_172) + z2 + z3;
    let p3 = o3 * Wrapping(12_299) + z1 + z4;
    [
        t10 + p3,
        t11 + p2,
        t12 + p1,
        t13 + p0,
        t13 - p0,
        t12 - p1,
        t11 - p2,
        t10 - p3,
    ]
}

#[inline]
fn narrow(x: [i16; 8]) -> [Wrapping<i32>; 8] {
    let product = |value: i16, factor: i32| Wrapping(i32::from(value) * factor);
    let even2 = product(x[2], 4433) + product(x[6], -10_704);
    let even3 = product(x[2], 10_703) + product(x[6], 4433);
    let even0 = (product(x[0], 1) + product(x[4], 1)) << 13;
    let even1 = (product(x[0], 1) - product(x[4], 1)) << 13;
    let (t10, t13, t11, t12) = (even0 + even3, even0 - even3, even1 + even2, even1 - even2);
    let (o0, o1, o2, o3) = (x[7], x[5], x[3], x[1]);
    let p0 = product(o0, -11_363) + product(o1, 9633) + product(o2, -6436) + product(o3, 2260);
    let p1 = product(o0, 9633) + product(o1, 2261) + product(o2, -11_362) + product(o3, 6437);
    let p2 = product(o0, -6436) + product(o1, -11_362) + product(o2, -2259) + product(o3, 9633);
    let p3 = product(o0, 2260) + product(o1, 6437) + product(o2, 9633) + product(o3, 11_363);
    [
        t10 + p3,
        t11 + p2,
        t12 + p1,
        t13 + p0,
        t13 - p0,
        t12 - p1,
        t11 - p2,
        t10 - p3,
    ]
}

fn fits(values: &[i32]) -> bool {
    values.iter().fold(0, |any, &value| {
        any | (value.wrapping_add(0x8000) as u32 >> 16)
    }) == 0
}

fn rows(space: &[[Wrapping<i32>; 8]; 8], out: &mut [u8], stride: usize) {
    for (row, input) in space.iter().enumerate() {
        let line = &mut out[row * stride..][..8];
        for (sample, value) in line.iter_mut().zip(pass(*input)) {
            *sample = (((value + Wrapping(1 << 17)) >> 18).0 + 128).clamp(0, 255) as u8;
        }
    }
}

pub(super) fn idct(block: &[i32; 64], last: usize, out: &mut [u8], stride: usize) {
    if last == 0 {
        let value = (((block[0] + 4) >> 3) + 128).clamp(0, 255) as u8;
        for line in out.chunks_mut(stride).take(8) {
            line[..8].fill(value);
        }
        return;
    }
    let lines = block.as_chunks::<8>().0;
    if !fits(block) {
        let mut space = [[Wrapping(0); 8]; 8];
        for column in 0..8 {
            let input: [Wrapping<i32>; 8] = array::from_fn(|row| Wrapping(lines[row][column]));
            let output = if input[1..].iter().fold(0, |any, value| any | value.0) == 0 {
                [input[0] << 2; 8]
            } else {
                pass(input).map(|value| (value + Wrapping(1 << 10)) >> 11)
            };
            for (line, value) in space.iter_mut().zip(output) {
                line[column] = value;
            }
        }
        return rows(&space, out, stride);
    }
    if last < 10 {
        inverse::<4>(lines, out, stride);
    } else {
        inverse::<8>(lines, out, stride);
    }
}

fn inverse<const SIDE: usize>(lines: &[[i32; 8]], out: &mut [u8], stride: usize) {
    let mut space = [[0; 8]; 8];
    for column in 0..SIDE {
        let output = narrow(array::from_fn(|row| {
            if row < SIDE {
                lines[row][column] as i16
            } else {
                0
            }
        }));
        for (line, value) in space.iter_mut().zip(output) {
            line[column] = ((value + Wrapping(1 << 10)) >> 11).0;
        }
    }
    if !fits(space.as_flattened()) {
        return rows(&space.map(|line| line.map(Wrapping)), out, stride);
    }
    let mut samples = [[0; 8]; 8];
    for row in 0..8 {
        let output = narrow(array::from_fn(|column| {
            if column < SIDE {
                space[row][column] as i16
            } else {
                0
            }
        }));
        for (line, value) in samples.iter_mut().zip(output) {
            line[row] = (((value + Wrapping(1 << 17)) >> 18).0 + 128).clamp(0, 255) as u8;
        }
    }
    for row in 0..8 {
        let line = &mut out[row * stride..][..8];
        for (sample, column) in line.iter_mut().zip(&samples) {
            *sample = column[row];
        }
    }
}
