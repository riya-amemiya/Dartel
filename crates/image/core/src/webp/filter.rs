#[derive(Clone, Copy, Default)]
pub(super) struct Strength {
    pub(super) limit: i32,
    pub(super) interior: i32,
    pub(super) variance: i32,
    pub(super) inner: bool,
}

pub(super) struct Planes {
    pub(super) luma: Vec<u8>,
    pub(super) blue: Vec<u8>,
    pub(super) red: Vec<u8>,
    pub(super) stride: usize,
}

#[derive(Clone, Copy)]
struct Edge {
    across: usize,
    along: usize,
    count: usize,
}

type Lanes = [i16; 16];

fn load(plane: &[u8], at: usize, edge: Edge) -> [Lanes; 8] {
    let mut taps = [[0; 16]; 8];
    let start = at - 4 * edge.across;
    if edge.along == 1 {
        for (tap, values) in taps.iter_mut().enumerate() {
            let from = start + tap * edge.across;
            for (value, &pixel) in values.iter_mut().zip(&plane[from..from + edge.count]) {
                *value = i16::from(pixel);
            }
        }
    } else {
        for lane in 0..edge.count {
            let from = start + lane * edge.along;
            for (values, &pixel) in taps.iter_mut().zip(&plane[from..from + 8]) {
                values[lane] = i16::from(pixel);
            }
        }
    }
    taps
}

fn store(plane: &mut [u8], at: usize, edge: Edge, taps: &[Lanes; 8]) {
    let start = at - 4 * edge.across;
    if edge.along == 1 {
        for (tap, values) in taps.iter().enumerate().take(7).skip(1) {
            let from = start + tap * edge.across;
            for (pixel, &value) in plane[from..from + edge.count].iter_mut().zip(values) {
                *pixel = value as u8;
            }
        }
    } else {
        for lane in 0..edge.count {
            let from = start + lane * edge.along;
            for (pixel, values) in plane[from + 1..from + 7].iter_mut().zip(&taps[1..7]) {
                *pixel = values[lane] as u8;
            }
        }
    }
}

fn signed(value: i16) -> i16 {
    value.clamp(-128, 127)
}

fn small(value: i16) -> i16 {
    value.clamp(-16, 15)
}

fn pixel(value: i16) -> i16 {
    value.clamp(0, 255)
}

fn simple(plane: &mut [u8], at: usize, edge: Edge, limit: i32) {
    let mut taps = load(plane, at, edge);
    let limit = (2 * limit + 1) as i16;
    let [_, _, p1, p0, q0, q1, _, _] = &mut taps;
    for lane in 0..16 {
        let (x1, x0, y0, y1) = (p1[lane], p0[lane], q0[lane], q1[lane]);
        let apply = mask(4 * (x0 - y0).abs() + (x1 - y1).abs() <= limit);
        let a = 3 * (y0 - x0) + signed(x1 - y1);
        p0[lane] = blend(apply, pixel(x0 + small((a + 3) >> 3)), x0);
        q0[lane] = blend(apply, pixel(y0 - small((a + 4) >> 3)), y0);
    }
    store(plane, at, edge, &taps);
}

fn mask(condition: bool) -> i16 {
    -i16::from(condition)
}

fn blend(mask: i16, chosen: i16, other: i16) -> i16 {
    (chosen & mask) | (other & !mask)
}

fn normal<const OUTER: bool>(plane: &mut [u8], at: usize, edge: Edge, strength: Strength) {
    let mut taps = load(plane, at, edge);
    let limit = (2 * strength.limit + 1) as i16;
    let interior = strength.interior as i16;
    let threshold = strength.variance as i16;
    let [p3, p2, p1, p0, q0, q1, q2, q3] = &mut taps;
    for lane in 0..16 {
        let (x3, x2, x1, x0) = (p3[lane], p2[lane], p1[lane], p0[lane]);
        let (y0, y1, y2, y3) = (q0[lane], q1[lane], q2[lane], q3[lane]);
        let apply = mask(4 * (x0 - y0).abs() + (x1 - y1).abs() <= limit)
            & mask(
                (x3 - x2)
                    .abs()
                    .max((x2 - x1).abs())
                    .max((x1 - x0).abs())
                    .max((y3 - y2).abs())
                    .max((y2 - y1).abs())
                    .max((y1 - y0).abs())
                    <= interior,
            );
        let variance = mask((x1 - x0).abs().max((y1 - y0).abs()) > threshold);
        let a = 3 * (y0 - x0) + signed(x1 - y1);
        let wide = apply & !variance;
        let two = apply & variance;
        let [n2, n1, n0, m0, m1, m2] = if OUTER {
            let a = signed(a);
            let [a1, a2, a3] = [27, 18, 9].map(|factor| (factor * a + 63) >> 7);
            [x2 + a3, x1 + a2, x0 + a1, y0 - a1, y1 - a2, y2 - a3]
        } else {
            let a = 3 * (y0 - x0);
            let a1 = small((a + 4) >> 3);
            let a2 = small((a + 3) >> 3);
            let a3 = (a1 + 1) >> 1;
            [x2, x1 + a3, x0 + a2, y0 - a1, y1 - a3, y2]
        };
        p2[lane] = blend(wide, pixel(n2), x2);
        p1[lane] = blend(wide, pixel(n1), x1);
        p0[lane] = blend(
            wide,
            pixel(n0),
            blend(two, pixel(x0 + small((a + 3) >> 3)), x0),
        );
        q0[lane] = blend(
            wide,
            pixel(m0),
            blend(two, pixel(y0 - small((a + 4) >> 3)), y0),
        );
        q1[lane] = blend(wide, pixel(m1), y1);
        q2[lane] = blend(wide, pixel(m2), y2);
    }
    store(plane, at, edge, &taps);
}

pub(super) fn row(planes: &mut Planes, strengths: &[Strength], row: usize, simple_only: bool) {
    let stride = planes.stride;
    let half = stride / 2;
    let columns = |count: usize, along: usize| Edge {
        across: 1,
        along,
        count,
    };
    let rows = |count: usize, across: usize| Edge {
        across,
        along: 1,
        count,
    };
    for (column, &strength) in strengths.iter().enumerate() {
        if strength.limit == 0 {
            continue;
        }
        let luma = row * 16 * stride + column * 16;
        let chroma = row * 8 * half + column * 8;
        let outer = Strength {
            limit: strength.limit + 4,
            ..strength
        };
        if simple_only {
            if column > 0 {
                simple(&mut planes.luma, luma, columns(16, stride), outer.limit);
            }
            if strength.inner {
                for offset in [4, 8, 12] {
                    simple(
                        &mut planes.luma,
                        luma + offset,
                        columns(16, stride),
                        strength.limit,
                    );
                }
            }
            if row > 0 {
                simple(&mut planes.luma, luma, rows(16, stride), outer.limit);
            }
            if strength.inner {
                for offset in [4, 8, 12] {
                    simple(
                        &mut planes.luma,
                        luma + offset * stride,
                        rows(16, stride),
                        strength.limit,
                    );
                }
            }
            continue;
        }
        if column > 0 {
            normal::<true>(&mut planes.luma, luma, columns(16, stride), outer);
            for plane in [&mut planes.blue, &mut planes.red] {
                normal::<true>(plane, chroma, columns(8, half), outer);
            }
        }
        if strength.inner {
            for offset in [4, 8, 12] {
                normal::<false>(
                    &mut planes.luma,
                    luma + offset,
                    columns(16, stride),
                    strength,
                );
            }
            for plane in [&mut planes.blue, &mut planes.red] {
                normal::<false>(plane, chroma + 4, columns(8, half), strength);
            }
        }
        if row > 0 {
            normal::<true>(&mut planes.luma, luma, rows(16, stride), outer);
            for plane in [&mut planes.blue, &mut planes.red] {
                normal::<true>(plane, chroma, rows(8, half), outer);
            }
        }
        if strength.inner {
            for offset in [4, 8, 12] {
                normal::<false>(
                    &mut planes.luma,
                    luma + offset * stride,
                    rows(16, stride),
                    strength,
                );
            }
            for plane in [&mut planes.blue, &mut planes.red] {
                normal::<false>(plane, chroma + 4 * half, rows(8, half), strength);
            }
        }
    }
}
