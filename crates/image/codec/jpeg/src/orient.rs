use dartel_image::Image;

pub(super) fn orient(mut image: Image, turn: u8) -> Image {
    let (width, height) = (image.width as isize, image.height as isize);
    let source = image.pixels.as_chunks_mut::<4>().0;
    let (start, across, down) = match turn {
        2 => {
            for line in source.chunks_exact_mut(width as usize) {
                line.reverse();
            }
            return image;
        }
        3 => {
            source.reverse();
            return image;
        }
        4 => {
            let (upper, lower) = source.split_at_mut((height / 2 * width) as usize);
            for (top, bottom) in upper
                .chunks_exact_mut(width as usize)
                .zip(lower.rchunks_exact_mut(width as usize))
            {
                top.swap_with_slice(bottom);
            }
            return image;
        }
        5 => (0, width, 1),
        6 => ((height - 1) * width, -width, 1),
        7 => (width * height - 1, -width, -1),
        8 => (width - 1, width, -1),
        _ => return image,
    };
    let mut pixels = vec![0; image.pixels.len()];
    let source = image.pixels.as_chunks::<4>().0;
    for (y, line) in pixels
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(height as usize)
        .enumerate()
    {
        let first = start + y as isize * down;
        for (x, pixel) in line.iter_mut().enumerate() {
            *pixel = source[(first + x as isize * across) as usize];
        }
    }
    Image {
        width: image.height,
        height: image.width,
        pixels,
    }
}

pub(super) fn exif(payload: &[u8]) -> Option<u8> {
    let tiff = payload.strip_prefix(b"Exif\0\0")?;
    let big = match tiff.get(..4)? {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let read = |at: usize, length: usize| {
        let bytes = tiff.get(at..at + length)?;
        let join = |value: usize, &byte: &u8| value << 8 | usize::from(byte);
        Some(if big {
            bytes.iter().fold(0, join)
        } else {
            bytes.iter().rev().fold(0, join)
        })
    };
    let directory = read(4, 4)?;
    (0..read(directory, 2)?)
        .map(|entry| directory + 2 + 12 * entry)
        .find(|&entry| read(entry, 2) == Some(0x0112))
        .and_then(|entry| read(entry + 8, 2))
        .filter(|turn| (1..=8).contains(turn))
        .map(|turn| turn as u8)
}
