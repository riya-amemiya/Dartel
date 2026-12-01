use super::lossless;

fn first(line: &mut [u8]) {
    let mut previous = 0_u8;
    for value in line {
        *value = value.wrapping_add(previous);
        previous = *value;
    }
}

fn horizontal(above: &[u8], line: &mut [u8]) {
    let mut previous = above[0];
    for value in line {
        *value = value.wrapping_add(previous);
        previous = *value;
    }
}

fn vertical(above: &[u8], line: &mut [u8]) {
    for (value, &up) in line.iter_mut().zip(above) {
        *value = value.wrapping_add(up);
    }
}

fn gradient(above: &[u8], line: &mut [u8]) {
    let mut left = above[0];
    let mut corner = above[0];
    for (value, &up) in line.iter_mut().zip(above) {
        left = value.wrapping_add(
            (i16::from(left) + i16::from(up) - i16::from(corner)).clamp(0, 255) as u8,
        );
        corner = up;
        *value = left;
    }
}

pub(super) fn decode(chunk: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let (&header, data) = chunk.split_first()?;
    if header & 3 > 1 || header >> 4 > 1 {
        return None;
    }
    let mut plane = match header & 3 {
        0 => data.get(..width * height)?.to_vec(),
        _ => lossless::argb(data, width, height)?
            .iter()
            .map(|&pixel| (pixel >> 8) as u8)
            .collect(),
    };
    let filter = match (header >> 2) & 3 {
        0 => return Some(plane),
        1 => horizontal,
        2 => vertical,
        _ => gradient,
    };
    first(&mut plane[..width]);
    for row in 1..height {
        let (above, line) = plane[(row - 1) * width..(row + 1) * width].split_at_mut(width);
        filter(above, line);
    }
    Some(plane)
}
