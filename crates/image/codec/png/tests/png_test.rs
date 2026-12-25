use dartel_image::Image;
use dartel_png::{decode, decode_within, encode, size};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const GRID: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x05, 0x08, 0x02, 0x00, 0x00, 0x00, 0x02, 0x0D, 0xB1,
    0xB2, 0x00, 0x00, 0x00, 0x1A, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x64, 0x60, 0x60, 0x30,
    0x62, 0x90, 0x84, 0x23, 0x16, 0x06, 0x23, 0x49, 0x06, 0x06, 0x04, 0x22, 0x95, 0x0F, 0x00, 0xB0,
    0x5E, 0x03, 0xFA, 0x52, 0x9C, 0x10, 0x65, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];
const GRID_DYNAMIC: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x05, 0x08, 0x02, 0x00, 0x00, 0x00, 0x02, 0x0D, 0xB1,
    0xB2, 0x00, 0x00, 0x00, 0x3B, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x05, 0xC1, 0x81, 0x00, 0xC0,
    0x30, 0x00, 0x03, 0xC1, 0xD7, 0x98, 0x46, 0x34, 0xAA, 0xF1, 0x1A, 0xD5, 0x88, 0x46, 0x35, 0x82,
    0xB5, 0x3B, 0x80, 0xF0, 0x49, 0xCA, 0x19, 0x42, 0xBE, 0x24, 0xE6, 0x34, 0x2E, 0x17, 0x4C, 0x3C,
    0x6A, 0xBD, 0xB3, 0xD0, 0x93, 0x6A, 0x6F, 0xDB, 0xF5, 0xC1, 0xCC, 0xAE, 0x6B, 0xF7, 0xB6, 0xFD,
    0x7E, 0x0B, 0x1D, 0x4D, 0xE7, 0xD9, 0xBE, 0x17, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
    0xAE, 0x42, 0x60, 0x82,
];
const GRID_INTERLACED: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x05, 0x08, 0x02, 0x00, 0x00, 0x01, 0x75, 0x0A, 0x81,
    0x24, 0x00, 0x00, 0x00, 0x34, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x45, 0xC8, 0xD1, 0x09, 0x00,
    0x20, 0x0C, 0xC4, 0xD0, 0x54, 0x5C, 0xA2, 0x6B, 0xDC, 0x4C, 0x19, 0xB6, 0x63, 0xF9, 0x21, 0x28,
    0x3C, 0x08, 0x04, 0x80, 0xC1, 0x62, 0x1C, 0x44, 0xB2, 0x18, 0x0B, 0x23, 0x91, 0x54, 0x68, 0xC9,
    0xC6, 0xF0, 0x52, 0xA4, 0xC3, 0x77, 0x77, 0x3F, 0x07, 0x81, 0x09, 0x0B, 0xFD, 0xA1, 0x55, 0x26,
    0x85, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
const RGBA: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x72, 0xB6, 0x0D,
    0x24, 0x00, 0x00, 0x00, 0x19, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x05, 0xC1, 0x01, 0x01, 0x00,
    0x00, 0x08, 0x80, 0x20, 0x7A, 0xD6, 0xB4, 0x9E, 0x1B, 0x88, 0xE4, 0x86, 0x94, 0x7D, 0x3D, 0x23,
    0x06, 0xBC, 0x93, 0xB0, 0x33, 0x6B, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42,
    0x60, 0x82,
];
const RGBA_WIDE: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x10, 0x06, 0x00, 0x00, 0x00, 0x22, 0x26, 0xD1,
    0x67, 0x00, 0x00, 0x00, 0x1E, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xFF, 0x9F, 0x81,
    0x81, 0x81, 0xE1, 0xFF, 0x7F, 0x08, 0x6E, 0x68, 0x60, 0x44, 0x70, 0xFF, 0xFF, 0x67, 0x60, 0x70,
    0x70, 0x00, 0x00, 0xE6, 0x9F, 0x0D, 0x76, 0x0F, 0x4E, 0xDF, 0x8C, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
const GRAY_ONE_BIT: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x01, 0x00, 0x00, 0x00, 0x00, 0x57, 0xD3, 0x40,
    0xCE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x28, 0x60, 0x78, 0x00,
    0x00, 0x02, 0x34, 0x01, 0x51, 0xEA, 0x5D, 0x19, 0x12, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];
const GRAY_TWO_BITS: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x02, 0x00, 0x00, 0x00, 0x00, 0x10, 0x73, 0x3A,
    0x1E, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x90, 0x66, 0x78, 0x02,
    0x00, 0x01, 0x39, 0x01, 0x00, 0x94, 0x47, 0x8E, 0xC4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];
const GRAY_FOUR_BITS: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x04, 0x00, 0x00, 0x00, 0x00, 0x9F, 0x33, 0xCF,
    0xBE, 0x00, 0x00, 0x00, 0x0E, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60, 0x5D, 0xCF, 0xF0,
    0x2B, 0x00, 0x00, 0x05, 0x1F, 0x01, 0xFF, 0x6A, 0x02, 0x53, 0xF7, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
const GRAY_EIGHT_BITS: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x08, 0x00, 0x00, 0x00, 0x00, 0x5A, 0xC3, 0x22,
    0xBF, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60, 0x08, 0x5D, 0xF5,
    0x9F, 0xE1, 0xFF, 0xAA, 0x50, 0x06, 0x00, 0x13, 0xF6, 0x03, 0xFD, 0xF7, 0xD2, 0x25, 0xB9, 0x00,
    0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
const GRAY_SIXTEEN_BITS: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x10, 0x00, 0x00, 0x00, 0x00, 0x0A, 0x53, 0xFE,
    0xFC, 0x00, 0x00, 0x00, 0x1A, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x05, 0xC1, 0x01, 0x01, 0x00,
    0x00, 0x00, 0x82, 0x20, 0x4F, 0x7A, 0xB2, 0x93, 0x06, 0x80, 0x6E, 0x45, 0x6D, 0x0A, 0x07, 0x47,
    0xCA, 0x07, 0xF9, 0xFC, 0x02, 0xCD, 0x09, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];
const GRAY_ALPHA: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x04, 0x00, 0x00, 0x00, 0xD8, 0xBF, 0xC5,
    0xAF, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x36, 0xFB, 0x3F, 0x9B,
    0x91, 0x41, 0x88, 0xE1, 0xBF, 0x03, 0x00, 0x10, 0xCF, 0x03, 0x26, 0x77, 0x30, 0xD0, 0x96, 0x00,
    0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
const PALETTE: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x02, 0x02, 0x03, 0x00, 0x00, 0x00, 0x02, 0xC6, 0x95,
    0xF0, 0x00, 0x00, 0x00, 0x0C, 0x50, 0x4C, 0x54, 0x45, 0x00, 0x00, 0x00, 0x55, 0x55, 0x55, 0xAA,
    0xAA, 0xAA, 0xFF, 0xFF, 0xFF, 0xC1, 0x7F, 0x62, 0xD1, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41,
    0x54, 0x08, 0xD7, 0x63, 0x90, 0x66, 0x78, 0x02, 0x00, 0x01, 0x39, 0x01, 0x00, 0x94, 0x47, 0x8E,
    0xC4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn checksum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte), |sum, _| {
            if sum & 1 == 1 {
                0xEDB8_8320 ^ (sum >> 1)
            } else {
                sum >> 1
            }
        })
    })
}

fn file(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    chunks
        .iter()
        .fold(SIGNATURE.to_vec(), |mut file, (kind, data)| {
            let body = [&kind[..], data].concat();
            file.extend_from_slice(&(data.len() as u32).to_be_bytes());
            file.extend_from_slice(&body);
            file.extend_from_slice(&checksum(&body).to_be_bytes());
            file
        })
}

fn header(width: u32, height: u32, depth: u8, color: u8, tail: [u8; 3]) -> Vec<u8> {
    [
        &width.to_be_bytes()[..],
        &height.to_be_bytes(),
        &[depth, color],
        &tail,
    ]
    .concat()
}

fn stored(data: &[u8]) -> Vec<u8> {
    let (low, high) = data.iter().fold((1_u32, 0_u32), |(low, high), &byte| {
        (
            (low + u32::from(byte)) % 65521,
            (high + low + u32::from(byte)) % 65521,
        )
    });
    [
        &[0x78, 0x01, 0x01][..],
        &(data.len() as u16).to_le_bytes(),
        &(!(data.len() as u16)).to_le_bytes(),
        data,
        &(high << 16 | low).to_be_bytes(),
    ]
    .concat()
}

fn picture(header: &[u8], scanlines: &[u8]) -> Vec<u8> {
    file(&[
        (b"IHDR", header),
        (b"IDAT", &stored(scanlines)),
        (b"IEND", &[]),
    ])
}

fn filtered(kind: u8, line: [u8; 3]) -> Option<Vec<u8>> {
    decode(&picture(
        &header(3, 2, 8, 0, [0; 3]),
        &[0, 10, 20, 30, kind, line[0], line[1], line[2]],
    ))
    .map(|image| image.pixels)
}

fn nearest(left: u8, above: u8, corner: u8) -> u8 {
    let estimate = i32::from(left) + i32::from(above) - i32::from(corner);
    [left, above, corner]
        .into_iter()
        .min_by_key(|&value| (estimate - i32::from(value)).abs())
        .unwrap_or(left)
}

fn noise(length: usize) -> Vec<u8> {
    (0..length)
        .scan(1_u32, |state, _| {
            *state ^= *state << 13;
            *state ^= *state >> 17;
            *state ^= *state << 5;
            Some((*state >> 24) as u8)
        })
        .collect()
}

fn undone(depth: u8, color: u8, step: usize) -> bool {
    let stride = 17 * step;
    let samples = noise(10 * stride);
    let blank = vec![0; stride];
    let rows = || std::iter::once(&blank[..]).chain(samples.chunks_exact(stride));
    let plain = samples
        .chunks_exact(stride)
        .flat_map(|line| [&[0], line].concat())
        .collect::<Vec<_>>();
    let filtered = rows()
        .zip(rows().skip(1))
        .zip((0..5).cycle())
        .flat_map(|((above, line), kind)| {
            let byte = move |index: usize| {
                let (left, corner) = if index < step {
                    (0, 0)
                } else {
                    (line[index - step], above[index - step])
                };
                line[index].wrapping_sub(match kind {
                    0 => 0,
                    1 => left,
                    2 => above[index],
                    3 => left.midpoint(above[index]),
                    _ => nearest(left, above[index], corner),
                })
            };
            std::iter::once(kind).chain((0..stride).map(byte))
        })
        .collect::<Vec<_>>();
    let header = header(17, 10, depth, color, [0; 3]);
    let image = decode(&picture(&header, &filtered));
    image.is_some() && image == decode(&picture(&header, &plain))
}

fn rejected(header: &[u8]) -> bool {
    decode(&file(&[
        (b"IHDR", header),
        (b"IDAT", &stored(&[0, 0])),
        (b"IEND", &[]),
    ]))
    .is_none()
}

fn gray(values: &[u8]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|&value| [value, value, value, 255])
        .collect()
}

fn image(width: u32, height: u32, pixels: Vec<u8>) -> Image {
    Image {
        width,
        height,
        pixels,
    }
}

fn grid() -> Vec<u8> {
    (0..5_u8)
        .flat_map(|y| (0..5).flat_map(move |x| [x * 50, y * 50, (x + y) * 25, 255]))
        .collect()
}

#[test]
fn image_compressed_with_fixed_codes_is_decoded() {
    let image = decode(GRID).map(|image| (image.width, image.height, image.pixels));
    assert_eq!(image, Some((5, 5, grid())));
}

#[test]
fn image_compressed_with_dynamic_codes_is_decoded() {
    assert_eq!(decode(GRID_DYNAMIC).map(|image| image.pixels), Some(grid()));
}

#[test]
fn interlaced_passes_are_woven_back_together() {
    assert_eq!(
        decode(GRID_INTERLACED).map(|image| image.pixels),
        Some(grid())
    );
}

#[test]
fn rgba_pixels_keep_their_alpha() {
    assert_eq!(
        decode(RGBA).map(|image| image.pixels),
        Some(vec![
            255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 255, 255, 255, 64
        ])
    );
}

#[test]
fn sixteen_bit_samples_keep_their_high_byte() {
    assert_eq!(
        decode(RGBA_WIDE).map(|image| image.pixels),
        Some(vec![
            255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 255, 255, 255, 64
        ])
    );
}

#[test]
fn one_bit_gray_becomes_black_and_white() {
    assert_eq!(
        decode(GRAY_ONE_BIT).map(|image| image.pixels),
        Some(gray(&[0, 255, 255, 255, 255, 255, 255, 0]))
    );
}

#[test]
fn two_bit_gray_spreads_over_the_full_range() {
    assert_eq!(
        decode(GRAY_TWO_BITS).map(|image| image.pixels),
        Some(gray(&[0, 85, 170, 255, 255, 170, 85, 0]))
    );
}

#[test]
fn four_bit_gray_spreads_over_the_full_range() {
    assert_eq!(
        decode(GRAY_FOUR_BITS).map(|image| image.pixels),
        Some(gray(&[0, 85, 170, 255, 255, 170, 85, 0]))
    );
}

#[test]
fn eight_bit_gray_fills_all_three_channels() {
    assert_eq!(
        decode(GRAY_EIGHT_BITS).map(|image| image.pixels),
        Some(gray(&[0, 85, 170, 255, 255, 170, 85, 0]))
    );
}

#[test]
fn sixteen_bit_gray_keeps_its_high_byte() {
    assert_eq!(
        decode(GRAY_SIXTEEN_BITS).map(|image| image.pixels),
        Some(gray(&[0, 85, 170, 255, 255, 170, 85, 0]))
    );
}

#[test]
fn gray_with_alpha_keeps_both_samples() {
    assert_eq!(
        decode(GRAY_ALPHA).map(|image| image.pixels),
        Some(vec![
            54, 54, 54, 255, 182, 182, 182, 128, 18, 18, 18, 0, 255, 255, 255, 64
        ])
    );
}

#[test]
fn palette_indexes_pick_their_colors() {
    assert_eq!(
        decode(PALETTE).map(|image| image.pixels),
        Some(gray(&[0, 85, 170, 255, 255, 170, 85, 0]))
    );
}

#[test]
fn unfiltered_scanline_is_taken_as_stored() {
    assert_eq!(
        filtered(0, [50, 10, 25]),
        Some(gray(&[10, 20, 30, 50, 10, 25]))
    );
}

#[test]
fn sub_filter_adds_the_pixel_to_the_left() {
    assert_eq!(
        filtered(1, [50, 216, 15]),
        Some(gray(&[10, 20, 30, 50, 10, 25]))
    );
}

#[test]
fn up_filter_adds_the_pixel_above() {
    assert_eq!(
        filtered(2, [40, 246, 251]),
        Some(gray(&[10, 20, 30, 50, 10, 25]))
    );
}

#[test]
fn average_filter_adds_the_mean_of_left_and_above() {
    assert_eq!(
        filtered(3, [45, 231, 5]),
        Some(gray(&[10, 20, 30, 50, 10, 25]))
    );
}

#[test]
fn paeth_filter_adds_the_closest_of_left_above_and_corner() {
    assert_eq!(
        filtered(4, [40, 216, 5]),
        Some(gray(&[10, 20, 30, 50, 10, 25]))
    );
}

#[test]
fn filters_of_gray_pixels_are_undone() {
    assert!(undone(8, 0, 1));
}

#[test]
fn filters_of_gray_pixels_with_alpha_are_undone() {
    assert!(undone(8, 4, 2));
}

#[test]
fn filters_of_rgb_pixels_are_undone() {
    assert!(undone(8, 2, 3));
}

#[test]
fn filters_of_rgba_pixels_are_undone() {
    assert!(undone(8, 6, 4));
}

#[test]
fn filters_of_sixteen_bit_rgb_pixels_are_undone() {
    assert!(undone(16, 2, 6));
}

#[test]
fn filters_of_sixteen_bit_rgba_pixels_are_undone() {
    assert!(undone(16, 6, 8));
}

#[test]
fn unknown_filter_type_is_rejected() {
    assert_eq!(filtered(5, [0, 0, 0]), None);
}

#[test]
fn gray_level_named_by_the_transparency_chunk_is_transparent() {
    let image = decode(&file(&[
        (b"IHDR", &header(3, 1, 8, 0, [0; 3])),
        (b"tRNS", &[0, 20]),
        (b"IDAT", &stored(&[0, 10, 20, 30])),
        (b"IEND", &[]),
    ]));
    assert_eq!(
        image.map(|image| image.pixels),
        Some(vec![10, 10, 10, 255, 20, 20, 20, 0, 30, 30, 30, 255])
    );
}

#[test]
fn rgb_color_named_by_the_transparency_chunk_is_transparent() {
    let image = decode(&file(&[
        (b"IHDR", &header(2, 1, 8, 2, [0; 3])),
        (b"tRNS", &[0, 40, 0, 50, 0, 60]),
        (b"IDAT", &stored(&[0, 10, 20, 30, 40, 50, 60])),
        (b"IEND", &[]),
    ]));
    assert_eq!(
        image.map(|image| image.pixels),
        Some(vec![10, 20, 30, 255, 40, 50, 60, 0])
    );
}

#[test]
fn rgb_pixels_without_a_transparency_chunk_are_opaque() {
    assert_eq!(
        decode(&picture(
            &header(2, 1, 8, 2, [0; 3]),
            &[0, 10, 20, 30, 40, 50, 60]
        ))
        .map(|image| image.pixels),
        Some(vec![10, 20, 30, 255, 40, 50, 60, 255])
    );
}

#[test]
fn palette_entries_take_alpha_from_the_transparency_chunk() {
    let image = decode(&file(&[
        (b"IHDR", &header(2, 1, 8, 3, [0; 3])),
        (b"PLTE", &[255, 0, 0, 0, 255, 0]),
        (b"tRNS", &[128]),
        (b"IDAT", &stored(&[0, 0, 1])),
        (b"IEND", &[]),
    ]));
    assert_eq!(
        image.map(|image| image.pixels),
        Some(vec![255, 0, 0, 128, 0, 255, 0, 255])
    );
}

#[test]
fn palette_index_past_the_table_is_rejected() {
    let image = decode(&file(&[
        (b"IHDR", &header(2, 1, 8, 3, [0; 3])),
        (b"PLTE", &[255, 0, 0, 0, 255, 0]),
        (b"IDAT", &stored(&[0, 0, 2])),
        (b"IEND", &[]),
    ]));
    assert_eq!(image, None);
}

#[test]
fn interlaced_image_smaller_than_the_pass_grid_keeps_its_pixel() {
    let image = decode(&picture(&header(1, 1, 8, 6, [0, 0, 1]), &[0, 1, 2, 3, 4]));
    assert_eq!(image.map(|image| image.pixels), Some(vec![1, 2, 3, 4]));
}

#[test]
fn image_data_split_over_chunks_is_joined() {
    let data = stored(&[0, 10, 20, 30]);
    let image = decode(&file(&[
        (b"IHDR", &header(3, 1, 8, 0, [0; 3])),
        (b"IDAT", &data[..4]),
        (b"IDAT", &data[4..]),
        (b"IEND", &[]),
    ]));
    assert_eq!(image.map(|image| image.pixels), Some(gray(&[10, 20, 30])));
}

#[test]
fn chunks_of_other_types_are_skipped() {
    let image = decode(&file(&[
        (b"IHDR", &header(3, 1, 8, 0, [0; 3])),
        (b"tEXt", b"note"),
        (b"IDAT", &stored(&[0, 10, 20, 30])),
        (b"IEND", &[]),
    ]));
    assert_eq!(image.map(|image| image.pixels), Some(gray(&[10, 20, 30])));
}

#[test]
fn file_without_the_signature_is_rejected() {
    assert_eq!(decode(&GRID[1..]), None);
}

#[test]
fn chunk_with_a_wrong_checksum_is_rejected() {
    let mut bytes = GRID.to_vec();
    bytes[45] ^= 1;
    assert_eq!(decode(&bytes), None);
}

#[test]
fn file_cut_inside_a_chunk_length_is_rejected() {
    assert_eq!(decode(&GRID[..10]), None);
}

#[test]
fn file_cut_inside_a_chunk_type_is_rejected() {
    assert_eq!(decode(&GRID[..14]), None);
}

#[test]
fn file_cut_inside_chunk_data_is_rejected() {
    assert_eq!(decode(&GRID[..20]), None);
}

#[test]
fn file_cut_inside_a_chunk_checksum_is_rejected() {
    assert_eq!(decode(&GRID[..31]), None);
}

#[test]
fn file_without_a_header_chunk_is_rejected() {
    assert_eq!(decode(&file(&[(b"IEND", &[])])), None);
}

#[test]
fn header_of_the_wrong_length_is_rejected() {
    assert!(rejected(&header(1, 1, 8, 0, [0; 3])[..12]));
}

#[test]
fn header_with_an_unknown_compression_method_is_rejected() {
    assert!(rejected(&header(1, 1, 8, 0, [1, 0, 0])));
}

#[test]
fn header_with_an_unknown_filter_method_is_rejected() {
    assert!(rejected(&header(1, 1, 8, 0, [0, 1, 0])));
}

#[test]
fn header_with_an_unknown_interlace_method_is_rejected() {
    assert!(rejected(&header(1, 1, 8, 0, [0, 0, 2])));
}

#[test]
fn header_without_columns_is_rejected() {
    assert!(rejected(&header(0, 1, 8, 0, [0; 3])));
}

#[test]
fn header_without_rows_is_rejected() {
    assert!(rejected(&header(1, 0, 8, 0, [0; 3])));
}

#[test]
fn header_wider_than_the_limit_is_rejected() {
    assert!(rejected(&header(4097, 1, 8, 0, [0; 3])));
}

#[test]
fn header_taller_than_the_limit_is_rejected() {
    assert!(rejected(&header(1, 4097, 8, 0, [0; 3])));
}

#[test]
fn gray_header_with_an_unsupported_depth_is_rejected() {
    assert!(rejected(&header(1, 1, 3, 0, [0; 3])));
}

#[test]
fn palette_header_with_an_unsupported_depth_is_rejected() {
    assert!(rejected(&header(1, 1, 16, 3, [0; 3])));
}

#[test]
fn rgb_header_with_an_unsupported_depth_is_rejected() {
    assert!(rejected(&header(1, 1, 4, 2, [0; 3])));
}

#[test]
fn header_with_an_unknown_color_type_is_rejected() {
    assert!(rejected(&header(1, 1, 8, 5, [0; 3])));
}

#[test]
fn image_data_shorter_than_the_image_is_rejected() {
    assert_eq!(
        decode(&picture(&header(2, 2, 8, 0, [0; 3]), &[0, 1, 2])),
        None
    );
}

#[test]
fn image_data_longer_than_the_image_is_rejected() {
    assert_eq!(
        decode(&picture(
            &header(2, 2, 8, 0, [0; 3]),
            &[0, 1, 2, 0, 3, 4, 0, 5, 6]
        )),
        None
    );
}

#[test]
fn broken_compressed_data_is_rejected() {
    let image = decode(&file(&[
        (b"IHDR", &header(1, 1, 8, 0, [0; 3])),
        (b"IDAT", &[0x78, 0x9C, 0x07]),
        (b"IEND", &[]),
    ]));
    assert_eq!(image, None);
}

#[test]
fn size_is_read_from_the_header() {
    assert_eq!(size(GRID), Some([5, 5]));
}

#[test]
fn size_past_the_decoding_limit_is_still_read() {
    let bytes = file(&[(b"IHDR", &header(4097, 70000, 8, 0, [0; 3]))]);
    assert_eq!(size(&bytes), Some([4097, 70000]));
}

#[test]
fn size_of_a_file_without_the_signature_is_unknown() {
    assert_eq!(size(&GRID[1..]), None);
}

#[test]
fn size_of_a_file_that_starts_with_another_chunk_is_unknown() {
    assert_eq!(size(&file(&[(b"IDAT", &[0; 13])])), None);
}

#[test]
fn size_of_a_file_cut_inside_the_header_is_unknown() {
    assert_eq!(size(&GRID[..23]), None);
}

#[test]
fn image_past_the_default_limit_is_decoded_within_a_larger_limit() {
    let image = decode_within(
        &picture(
            &header(4097, 1, 8, 0, [0; 3]),
            &[&[0][..], &[7; 4097]].concat(),
        ),
        4097,
    );
    assert_eq!(
        image.map(|image| (image.width, image.height, image.pixels)),
        Some((4097, 1, gray(&[7; 4097])))
    );
}

#[test]
fn image_wider_than_the_given_limit_is_rejected() {
    let bytes = picture(&header(3, 1, 8, 0, [0; 3]), &[0; 4]);
    assert_eq!(decode_within(&bytes, 2), None);
}

#[test]
fn image_taller_than_the_given_limit_is_rejected() {
    let bytes = picture(&header(1, 3, 8, 0, [0; 3]), &[0; 6]);
    assert_eq!(decode_within(&bytes, 2), None);
}

#[test]
fn encoded_opaque_image_has_an_rgb_header() {
    let bytes = encode(&image(5, 5, grid()));
    assert_eq!(bytes[..33], GRID[..33]);
}

#[test]
fn encoded_opaque_image_decodes_to_itself() {
    let image = image(5, 5, grid());
    assert_eq!(decode(&encode(&image)), Some(image));
}

#[test]
fn encoded_image_with_a_transparent_pixel_has_an_rgba_header() {
    let bytes = encode(&image(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 254]));
    assert_eq!(
        bytes[..33],
        file(&[(b"IHDR", &header(2, 1, 8, 6, [0; 3]))])[..]
    );
}

#[test]
fn encoded_image_with_a_transparent_pixel_keeps_its_alpha() {
    let image = image(2, 2, (0..16).collect());
    assert_eq!(decode(&encode(&image)), Some(image));
}

#[test]
fn encoded_image_ends_with_an_empty_end_chunk() {
    let bytes = encode(&image(1, 1, vec![9, 8, 7, 255]));
    assert!(bytes.ends_with(&file(&[(b"IEND", &[])])[SIGNATURE.len()..]));
}

#[test]
fn encoded_image_past_the_default_limit_decodes_within_its_size() {
    let image = image(5000, 1, gray(&[7; 5000]));
    assert_eq!(decode_within(&encode(&image), 5000), Some(image));
}
