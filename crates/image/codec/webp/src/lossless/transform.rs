use super::subsample;

const BLACK: u32 = 0xFF00_0000;

pub(super) fn add(pixel: u32, other: u32) -> u32 {
    ((pixel & 0xFF00_FF00).wrapping_add(other & 0xFF00_FF00) & 0xFF00_FF00)
        | ((pixel & 0x00FF_00FF) + (other & 0x00FF_00FF)) & 0x00FF_00FF
}

fn average(pixel: u32, other: u32) -> u32 {
    (((pixel ^ other) & 0xFEFE_FEFE) >> 1) + (pixel & other)
}

fn channel(pixel: u32, shift: u32) -> i32 {
    ((pixel >> shift) & 0xFF) as i32
}

fn per_channel(combine: impl Fn(u32) -> i32) -> u32 {
    [0, 8, 16, 24].into_iter().fold(0, |pixel, shift| {
        pixel | (combine(shift).clamp(0, 255) as u32) << shift
    })
}

fn select(top: u32, left: u32, corner: u32) -> u32 {
    let distance = |pixel: u32| -> i32 {
        [0, 8, 16, 24]
            .into_iter()
            .map(|shift| (channel(pixel, shift) - channel(corner, shift)).abs())
            .sum()
    };
    if distance(left) <= distance(top) {
        top
    } else {
        left
    }
}

fn full(left: u32, top: u32, corner: u32) -> u32 {
    per_channel(|shift| channel(left, shift) + channel(top, shift) - channel(corner, shift))
}

fn half(left: u32, top: u32, corner: u32) -> u32 {
    let mean = average(left, top);
    per_channel(|shift| channel(mean, shift) + (channel(mean, shift) - channel(corner, shift)) / 2)
}

fn run(
    line: &mut [u32],
    above: &[u32],
    span: std::ops::Range<usize>,
    predict: impl Fn(u32, u32, u32, u32) -> u32,
) {
    let last = line.len() - 1;
    let end = span.end.min(last).max(span.start);
    let (done, rest) = line.split_at_mut(span.start);
    let left = rest[..end - span.start]
        .iter_mut()
        .zip(&above[span.start..end])
        .zip(&above[span.start - 1..])
        .zip(above.get(span.start + 1..).unwrap_or_default())
        .fold(
            done[span.start - 1],
            |left, (((pixel, &top), &corner), &right)| {
                *pixel = add(*pixel, predict(left, top, corner, right));
                *pixel
            },
        );
    if span.contains(&last) {
        line[last] = add(
            line[last],
            predict(left, above[last], above[last - 1], line[0]),
        );
    }
}

fn parallel(
    line: &mut [u32],
    above: &[u32],
    span: std::ops::Range<usize>,
    predict: impl Fn(u32, u32, u32) -> u32,
) {
    let last = line.len() - 1;
    let end = span.end.min(last).max(span.start);
    for (((pixel, &top), &corner), &right) in line[span.start..end]
        .iter_mut()
        .zip(&above[span.start..end])
        .zip(&above[span.start - 1..])
        .zip(above.get(span.start + 1..).unwrap_or_default())
    {
        *pixel = add(*pixel, predict(top, corner, right));
    }
    if span.contains(&last) {
        line[last] = add(line[last], predict(above[last], above[last - 1], line[0]));
    }
}

pub(super) fn predict(pixels: &mut [u32], width: usize, shift: u32, modes: &[u32]) {
    let tiles = subsample(width, shift);
    pixels[0] = add(pixels[0], BLACK);
    for index in 1..width {
        pixels[index] = add(pixels[index], pixels[index - 1]);
    }
    for row in 1..pixels.len() / width {
        let (done, rest) = pixels.split_at_mut(row * width);
        let above = &done[(row - 1) * width..];
        let line = &mut rest[..width];
        line[0] = add(line[0], above[0]);
        let first = (row >> shift) * tiles;
        for (tile, &mode) in modes[first..first + tiles].iter().enumerate() {
            let span = (tile << shift).max(1)..((tile + 1) << shift).min(width);
            match (mode >> 8) & 15 {
                1 => run(line, above, span, |left, _, _, _| left),
                2 => parallel(line, above, span, |top, _, _| top),
                3 => parallel(line, above, span, |_, _, right| right),
                4 => parallel(line, above, span, |_, corner, _| corner),
                5 => run(line, above, span, |left, top, _, right| {
                    average(average(left, right), top)
                }),
                6 => run(line, above, span, |left, _, corner, _| {
                    average(left, corner)
                }),
                7 => run(line, above, span, |left, top, _, _| average(left, top)),
                8 => parallel(line, above, span, |top, corner, _| average(corner, top)),
                9 => parallel(line, above, span, |top, _, right| average(top, right)),
                10 => run(line, above, span, |left, top, corner, right| {
                    average(average(left, corner), average(top, right))
                }),
                11 => run(line, above, span, |left, top, corner, _| {
                    select(top, left, corner)
                }),
                12 => run(line, above, span, |left, top, corner, _| {
                    full(left, top, corner)
                }),
                13 => run(line, above, span, |left, top, corner, _| {
                    half(left, top, corner)
                }),
                _ => parallel(line, above, span, |_, _, _| BLACK),
            }
        }
    }
}

fn signed(value: u32) -> i16 {
    i16::from(value as u8 as i8)
}

pub(super) fn decorrelate(pixels: &mut [u32], width: usize, shift: u32, codes: &[u32]) {
    let tiles = subsample(width, shift);
    for (row, line) in pixels.chunks_exact_mut(width).enumerate() {
        let codes = &codes[(row >> shift) * tiles..];
        for (segment, &code) in line.chunks_mut(1 << shift).zip(codes) {
            let [green_red, green_blue, red_blue] = [code, code >> 8, code >> 16].map(signed);
            for pixel in segment {
                let green = signed(*pixel >> 8);
                let red = ((*pixel >> 16) as u8).wrapping_add(((green_red * green) >> 5) as u8);
                let blue = (*pixel as u8)
                    .wrapping_add(((green_blue * green) >> 5) as u8)
                    .wrapping_add(((red_blue * signed(u32::from(red))) >> 5) as u8);
                *pixel = (*pixel & 0xFF00_FF00) | u32::from(red) << 16 | u32::from(blue);
            }
        }
    }
}

pub(super) fn green(pixels: &mut [u32]) {
    for pixel in pixels {
        let green = (*pixel >> 8) & 0xFF;
        *pixel =
            (*pixel & 0xFF00_FF00) | ((*pixel & 0x00FF_00FF) + (green << 16 | green)) & 0x00FF_00FF;
    }
}

pub(super) fn expand(packed: &[u32], width: usize, shift: u32, palette: &[u32]) -> Vec<u32> {
    let size = 8 >> shift;
    let mask = (1 << size) - 1;
    packed
        .chunks_exact(subsample(width, shift))
        .flat_map(|line| {
            line.iter()
                .flat_map(|&pixel| {
                    let index = (pixel >> 8) & 0xFF;
                    (0..1 << shift)
                        .map(move |part| palette[(index >> (part * size) & mask) as usize])
                })
                .take(width)
        })
        .collect()
}
