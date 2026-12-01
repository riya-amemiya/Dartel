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

type Lanes = [i16; 16];

fn signed(value: i16) -> i16 {
    value.clamp(-128, 127)
}

fn small(value: i16) -> i16 {
    value.clamp(-16, 15)
}

fn pixel(value: i16) -> i16 {
    value.clamp(0, 255)
}

fn mask(condition: bool) -> i16 {
    -i16::from(condition)
}

fn blend(mask: i16, chosen: i16, other: i16) -> i16 {
    (chosen & mask) | (other & !mask)
}

fn simple(taps: &mut [Lanes], limit: i32) {
    let [_, _, p1, p0, q0, q1, _, _] = taps else {
        return;
    };
    let limit = (2 * limit + 1) as i16;
    for lane in 0..16 {
        let (x1, x0, y0, y1) = (p1[lane], p0[lane], q0[lane], q1[lane]);
        let apply = mask(4 * (x0 - y0).abs() + (x1 - y1).abs() <= limit);
        let a = 3 * (y0 - x0) + signed(x1 - y1);
        p0[lane] = blend(apply, pixel(x0 + small((a + 3) >> 3)), x0);
        q0[lane] = blend(apply, pixel(y0 - small((a + 4) >> 3)), y0);
    }
}

fn normal<const OUTER: bool>(taps: &mut [Lanes], strength: Strength) {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = taps else {
        return;
    };
    let limit = (2 * strength.limit + 1) as i16;
    let interior = strength.interior as i16;
    let threshold = strength.variance as i16;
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
}

fn edges(tile: &mut [Lanes], outer: bool, strength: Strength, simple_only: bool) {
    if outer {
        let outer = Strength {
            limit: strength.limit + 4,
            ..strength
        };
        if simple_only {
            simple(&mut tile[..8], outer.limit);
        } else {
            normal::<true>(&mut tile[..8], outer);
        }
    }
    if strength.inner {
        for at in (8..tile.len()).step_by(4) {
            if simple_only {
                simple(&mut tile[at - 4..at + 4], strength.limit);
            } else {
                normal::<false>(&mut tile[at - 4..at + 4], strength);
            }
        }
    }
}

fn gather<const COUNT: usize, const WIDTH: usize, const SPAN: usize, const FIRST: usize>(
    planes: &[&mut [u8]; COUNT],
    at: usize,
    stride: usize,
    tile: &mut [Lanes],
) {
    for (part, plane) in planes.iter().enumerate() {
        for line in 0..WIDTH {
            let Some(values) = plane
                .get(at + line * stride + FIRST - 4..)
                .and_then(<[u8]>::first_chunk::<SPAN>)
            else {
                continue;
            };
            for (taps, &value) in tile[FIRST..].iter_mut().zip(values) {
                taps[part * WIDTH + line] = i16::from(value);
            }
        }
    }
}

fn scatter<const COUNT: usize, const WIDTH: usize, const SPAN: usize, const FIRST: usize>(
    planes: [&mut [u8]; COUNT],
    at: usize,
    stride: usize,
    tile: &[Lanes],
) {
    for (part, plane) in planes.into_iter().enumerate() {
        for line in 0..WIDTH {
            let Some(values) = plane
                .get_mut(at + line * stride + FIRST - 4..)
                .and_then(<[u8]>::first_chunk_mut::<SPAN>)
            else {
                continue;
            };
            for (value, taps) in values.iter_mut().zip(&tile[FIRST..]) {
                *value = taps[part * WIDTH + line] as u8;
            }
        }
    }
}

fn columns<const COUNT: usize, const WIDTH: usize, const TAPS: usize, const INNER: usize>(
    planes: [&mut [u8]; COUNT],
    at: usize,
    stride: usize,
    outer: bool,
    apply: impl FnOnce(&mut [Lanes]),
) {
    let mut tile = [[0; 16]; TAPS];
    if outer {
        gather::<COUNT, WIDTH, TAPS, 0>(&planes, at, stride, &mut tile);
        apply(&mut tile);
        scatter::<COUNT, WIDTH, TAPS, 0>(planes, at, stride, &tile);
    } else {
        gather::<COUNT, WIDTH, INNER, 4>(&planes, at, stride, &mut tile);
        apply(&mut tile);
        scatter::<COUNT, WIDTH, INNER, 4>(planes, at, stride, &tile);
    }
}

fn rows<const COUNT: usize, const WIDTH: usize, const TAPS: usize>(
    planes: [&mut [u8]; COUNT],
    at: usize,
    stride: usize,
    outer: bool,
    apply: impl FnOnce(&mut [Lanes]),
) {
    let first = if outer { 0 } else { 4 };
    let mut tile = [[0; 16]; TAPS];
    for (part, plane) in planes.iter().enumerate() {
        for (index, taps) in tile.iter_mut().enumerate().skip(first) {
            let Some(values) = plane
                .get(at + index * stride - 4 * stride..)
                .and_then(<[u8]>::first_chunk::<WIDTH>)
            else {
                continue;
            };
            taps.as_chunks_mut::<WIDTH>().0[part] = values.map(i16::from);
        }
    }
    apply(&mut tile);
    for (part, plane) in planes.into_iter().enumerate() {
        for (index, taps) in tile.iter().enumerate().skip(first) {
            let Some(values) = plane
                .get_mut(at + index * stride - 4 * stride..)
                .and_then(<[u8]>::first_chunk_mut::<WIDTH>)
            else {
                continue;
            };
            *values = taps.as_chunks::<WIDTH>().0[part].map(|lane| lane as u8);
        }
    }
}

pub(super) fn row(planes: &mut Planes, strengths: &[Strength], row: usize, simple_only: bool) {
    let stride = planes.stride;
    let half = stride / 2;
    for (column, &strength) in strengths.iter().enumerate() {
        if strength.limit == 0 {
            continue;
        }
        let luma = row * 16 * stride + column * 16;
        let chroma = row * 8 * half + column * 8;
        columns::<1, 16, 20, 16>([&mut planes.luma], luma, stride, column > 0, |tile| {
            edges(tile, column > 0, strength, simple_only);
        });
        rows::<1, 16, 20>([&mut planes.luma], luma, stride, row > 0, |tile| {
            edges(tile, row > 0, strength, simple_only);
        });
        if !simple_only {
            columns::<2, 8, 12, 8>(
                [&mut planes.blue, &mut planes.red],
                chroma,
                half,
                column > 0,
                |tile| edges(tile, column > 0, strength, false),
            );
            rows::<2, 8, 12>(
                [&mut planes.blue, &mut planes.red],
                chroma,
                half,
                row > 0,
                |tile| edges(tile, row > 0, strength, false),
            );
        }
    }
}
