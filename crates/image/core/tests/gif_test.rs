use std::collections::HashMap;

use dartel_image::gif::{decode, frames, size};
use dartel_image::{Animation, Repeat};

const STILL: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x05, 0x00, 0x04, 0x00, 0xF1, 0x00, 0x00, 0xFF, 0x00, 0x00,
    0xAA, 0x00, 0x55, 0x55, 0x00, 0xAA, 0x00, 0x00, 0xFF, 0x21, 0xF9, 0x04, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67, 0x69, 0x63, 0x6B, 0x0E,
    0x67, 0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35, 0x34, 0x35, 0x00, 0x2C,
    0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x04, 0x00, 0x00, 0x02, 0x07, 0x84, 0x1D, 0x99, 0xC2, 0x3C,
    0xFF, 0x0A, 0x00, 0x3B,
];
const STILL_PIXELS: &[u8] = &[
    0xFF, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF,
    0xFF, 0x00, 0x00, 0xFF, 0xAA, 0x00, 0x55, 0xFF, 0xAA, 0x00, 0x55, 0xFF, 0xAA, 0x00, 0x55, 0xFF,
    0xAA, 0x00, 0x55, 0xFF, 0xAA, 0x00, 0x55, 0xFF, 0x55, 0x00, 0xAA, 0xFF, 0x55, 0x00, 0xAA, 0xFF,
    0x55, 0x00, 0xAA, 0xFF, 0x55, 0x00, 0xAA, 0xFF, 0x55, 0x00, 0xAA, 0xFF, 0x00, 0x00, 0xFF, 0xFF,
    0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0xFF, 0xFF,
];
const INTERLACED: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x03, 0x00, 0x0A, 0x00, 0xF3, 0x09, 0x00, 0x00, 0x00, 0x00,
    0x1C, 0x1C, 0x1C, 0x39, 0x39, 0x39, 0x55, 0x55, 0x55, 0x71, 0x71, 0x71, 0x8E, 0x8E, 0x8E, 0xAA,
    0xAA, 0xAA, 0xC6, 0xC6, 0xC6, 0xE3, 0xE3, 0xE3, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0xF9, 0x04,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67,
    0x69, 0x63, 0x6B, 0x0E, 0x67, 0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35,
    0x34, 0x35, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0x0A, 0x00, 0x40, 0x04, 0x0F, 0x30,
    0xC9, 0x40, 0x8B, 0x3D, 0x78, 0x68, 0xC4, 0x8D, 0x27, 0xA0, 0x20, 0x02, 0x64, 0x04, 0x00, 0x3B,
];
const INTERLACED_PIXELS: &[u8] = &[
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xE3, 0xE3, 0xE3, 0xFF,
    0xE3, 0xE3, 0xE3, 0xFF, 0xE3, 0xE3, 0xE3, 0xFF, 0xC6, 0xC6, 0xC6, 0xFF, 0xC6, 0xC6, 0xC6, 0xFF,
    0xC6, 0xC6, 0xC6, 0xFF, 0xAA, 0xAA, 0xAA, 0xFF, 0xAA, 0xAA, 0xAA, 0xFF, 0xAA, 0xAA, 0xAA, 0xFF,
    0x8E, 0x8E, 0x8E, 0xFF, 0x8E, 0x8E, 0x8E, 0xFF, 0x8E, 0x8E, 0x8E, 0xFF, 0x71, 0x71, 0x71, 0xFF,
    0x71, 0x71, 0x71, 0xFF, 0x71, 0x71, 0x71, 0xFF, 0x55, 0x55, 0x55, 0xFF, 0x55, 0x55, 0x55, 0xFF,
    0x55, 0x55, 0x55, 0xFF, 0x39, 0x39, 0x39, 0xFF, 0x39, 0x39, 0x39, 0xFF, 0x39, 0x39, 0x39, 0xFF,
    0x1C, 0x1C, 0x1C, 0xFF, 0x1C, 0x1C, 0x1C, 0xFF, 0x1C, 0x1C, 0x1C, 0xFF, 0x00, 0x00, 0x00, 0xFF,
    0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0xFF,
];
const ANIMATION: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x06, 0x00, 0x05, 0x00, 0xF2, 0x00, 0x00, 0xFF, 0x00, 0x00,
    0x00, 0xFF, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0xFF, 0x0B, 0x4E, 0x45, 0x54, 0x53, 0x43, 0x41, 0x50, 0x45,
    0x32, 0x2E, 0x30, 0x03, 0x01, 0x01, 0x00, 0x00, 0x21, 0xF9, 0x04, 0x04, 0x05, 0x00, 0x00, 0x00,
    0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67, 0x69, 0x63, 0x6B, 0x0E, 0x67,
    0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35, 0x34, 0x35, 0x00, 0x2C, 0x00,
    0x00, 0x00, 0x00, 0x06, 0x00, 0x05, 0x00, 0x00, 0x03, 0x06, 0x38, 0xBA, 0x23, 0xFC, 0x30, 0x26,
    0x00, 0x21, 0xF9, 0x04, 0x05, 0x05, 0x00, 0x04, 0x00, 0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67,
    0x65, 0x4D, 0x61, 0x67, 0x69, 0x63, 0x6B, 0x0E, 0x67, 0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E,
    0x34, 0x35, 0x34, 0x35, 0x34, 0x35, 0x00, 0x2C, 0x01, 0x00, 0x01, 0x00, 0x03, 0x00, 0x03, 0x00,
    0x00, 0x03, 0x04, 0x38, 0x42, 0xDC, 0x92, 0x00, 0x21, 0xF9, 0x04, 0x0C, 0x05, 0x00, 0x00, 0x00,
    0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67, 0x69, 0x63, 0x6B, 0x0E, 0x67,
    0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35, 0x34, 0x35, 0x00, 0x2C, 0x04,
    0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x03, 0x02, 0x08, 0x09, 0x00, 0x21, 0xF9, 0x04,
    0x0D, 0x05, 0x00, 0x04, 0x00, 0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67,
    0x69, 0x63, 0x6B, 0x0E, 0x67, 0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35,
    0x34, 0x35, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x00, 0x03, 0x07, 0x18,
    0x41, 0xA4, 0xC3, 0x10, 0x8E, 0x04, 0x00, 0x3B,
];
const ANIMATION_SCREENS: [&str; 4] = [
    "nnnnnn nynnnn nnnnnn nnnnnn nnnnnn",
    "nnnnnn nnynnn nnnnnn nnnynn nnnnnn",
    "nnnnnn nnynnn nnnnrn nnnynn nnnnnn",
    "ggnnnn ggnnnn nnnnnn nnnnnn nnnnnn",
];
const PALETTE: [[u8; 3]; 4] = [[0, 0, 0], [255, 0, 0], [0, 255, 0], [0, 0, 255]];
const OTHERS: [[u8; 3]; 2] = [[255, 255, 255], [255, 255, 0]];

fn pixels(screen: &str) -> Vec<u8> {
    screen
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .flat_map(|letter| match letter {
            'k' => [0, 0, 0, 255],
            'r' => [255, 0, 0, 255],
            'g' => [0, 255, 0, 255],
            'b' => [0, 0, 255, 255],
            'w' => [255, 255, 255, 255],
            'y' => [255, 255, 0, 255],
            'n' => [0, 0, 128, 255],
            _ => [0, 0, 0, 0],
        })
        .collect()
}

fn table(colors: &[[u8; 3]]) -> u8 {
    if colors.is_empty() {
        0
    } else {
        0x80 | (colors.len().trailing_zeros() - 1) as u8
    }
}

fn header(signature: [u8; 6], width: u16, height: u16, colors: &[[u8; 3]]) -> Vec<u8> {
    [
        &signature[..],
        &width.to_le_bytes(),
        &height.to_le_bytes(),
        &[table(colors), 0, 0],
        colors.as_flattened(),
    ]
    .concat()
}

fn screen(width: u16, height: u16) -> Vec<u8> {
    header(*b"GIF89a", width, height, &PALETTE)
}

fn blocks(data: &[u8]) -> Vec<u8> {
    data.chunks(255)
        .flat_map(|chunk| [&[chunk.len() as u8][..], chunk].concat())
        .chain([0])
        .collect()
}

fn control(disposal: u8, delay: u16, transparent: Option<u8>) -> Vec<u8> {
    [
        &[
            0x21,
            0xF9,
            4,
            disposal << 2 | u8::from(transparent.is_some()),
        ][..],
        &delay.to_le_bytes(),
        &[transparent.unwrap_or(0), 0],
    ]
    .concat()
}

fn application(name: &[u8; 11], data: &[u8]) -> Vec<u8> {
    [&[0x21, 0xFF, 11][..], name, &blocks(data)].concat()
}

fn netscape(count: u16) -> Vec<u8> {
    application(b"NETSCAPE2.0", &[&[1][..], &count.to_le_bytes()].concat())
}

fn pack(minimum: u8, codes: &[u16]) -> Vec<u8> {
    let clear = 1_u16 << minimum;
    let (mut next, mut size, mut first) = (clear + 2, u32::from(minimum) + 1, true);
    let (mut bytes, mut hold, mut count) = (Vec::new(), 0_u32, 0_u32);
    for &code in codes {
        hold |= u32::from(code) << count;
        count += size;
        while count >= 8 {
            bytes.push(hold as u8);
            hold >>= 8;
            count -= 8;
        }
        if code == clear {
            (next, size, first) = (clear + 2, u32::from(minimum) + 1, true);
        } else if code != clear + 1 {
            if !first && next < 4096 {
                next += 1;
                if next == 1 << size && size < 12 {
                    size += 1;
                }
            }
            first = false;
        }
    }
    if count > 0 {
        bytes.push(hold as u8);
    }
    bytes
}

fn compress(minimum: u8, indices: &[u8]) -> Vec<u16> {
    let clear = 1_u16 << minimum;
    let mut codes = vec![clear];
    let mut strings = HashMap::new();
    let mut next = clear + 2;
    let mut run: Option<u16> = None;
    for &index in indices {
        run = Some(match run {
            None => u16::from(index),
            Some(prefix) => {
                if let Some(&code) = strings.get(&(prefix, index)) {
                    code
                } else {
                    codes.push(prefix);
                    if next == 4096 {
                        codes.push(clear);
                        strings.clear();
                        next = clear + 2;
                    } else {
                        strings.insert((prefix, index), next);
                        next += 1;
                    }
                    u16::from(index)
                }
            }
        });
    }
    codes.extend(run);
    codes.push(clear + 1);
    codes
}

fn descriptor(rect: [u16; 4], interlaced: bool, colors: &[[u8; 3]]) -> Vec<u8> {
    [
        &[0x2C][..],
        &rect.map(u16::to_le_bytes).concat(),
        &[table(colors) | if interlaced { 0x40 } else { 0 }],
        colors.as_flattened(),
    ]
    .concat()
}

fn coded(rect: [u16; 4], minimum: u8, codes: &[u16]) -> Vec<u8> {
    [
        &descriptor(rect, false, &[])[..],
        &[minimum],
        &blocks(&pack(minimum, codes)),
    ]
    .concat()
}

fn frame(rect: [u16; 4], indices: &[u8]) -> Vec<u8> {
    coded(rect, 2, &compress(2, indices))
}

fn file(parts: &[&[u8]]) -> Vec<u8> {
    [parts.concat(), vec![0x3B]].concat()
}

fn still(parts: &[&[u8]]) -> Option<Vec<u8>> {
    decode(&file(parts), 4096).map(|image| image.pixels)
}

fn shown(data: &[u8]) -> Vec<Vec<u8>> {
    let mut frames = frames(data, 4096).unwrap();
    std::iter::from_fn(|| frames.advance().map(|frame| frame.image.pixels.clone())).collect()
}

fn delays(data: &[u8]) -> Vec<u32> {
    let mut frames = frames(data, 4096).unwrap();
    std::iter::from_fn(|| frames.advance().map(|frame| frame.delay)).collect()
}

fn repeat(data: &[u8]) -> Repeat {
    let mut frames = frames(data, 4096).unwrap();
    while frames.advance().is_some() {}
    frames.repeat()
}

fn disposed(disposal: u8) -> Vec<Vec<u8>> {
    shown(&file(&[
        &screen(2, 1),
        &control(disposal, 0, None),
        &frame([0, 0, 2, 1], &[1, 1]),
        &frame([1, 0, 1, 1], &[2]),
    ]))
}

#[test]
fn size_reads_the_logical_screen() {
    assert_eq!(size(&screen(300, 200)), Some([300, 200]));
}

#[test]
fn size_reads_a_gif87a_screen() {
    assert_eq!(size(&header(*b"GIF87a", 7, 9, &[])), Some([7, 9]));
}

#[test]
fn size_rejects_data_without_a_gif_signature() {
    assert_eq!(size(&header(*b"GIF88a", 7, 9, &[])), None);
}

#[test]
fn size_rejects_a_cut_screen_descriptor() {
    assert_eq!(size(&screen(7, 9)[..12]), None);
}

#[test]
fn size_needs_no_color_table() {
    assert_eq!(size(&screen(7, 9)[..13]), Some([7, 9]));
}

#[test]
fn still_image_matches_imagemagick() {
    assert_eq!(
        decode(STILL, 4096).map(|image| (image.width, image.height, image.pixels)),
        Some((5, 4, STILL_PIXELS.to_vec()))
    );
}

#[test]
fn interlaced_rows_are_put_back_in_order() {
    assert_eq!(
        decode(INTERLACED, 4096).map(|image| image.pixels),
        Some(INTERLACED_PIXELS.to_vec())
    );
}

#[test]
fn interlaced_frame_shorter_than_eight_rows_keeps_its_row_order() {
    assert_eq!(
        still(&[
            &screen(1, 3),
            &descriptor([0, 0, 1, 3], true, &[]),
            &[2],
            &blocks(&pack(2, &[4, 1, 3, 2, 5])),
        ]),
        Some(pixels("r g b"))
    );
}

#[test]
fn gif87a_image_is_decoded() {
    assert_eq!(
        still(&[
            &header(*b"GIF87a", 2, 1, &PALETTE),
            &frame([0, 0, 2, 1], &[1, 2])
        ]),
        Some(pixels("r g"))
    );
}

#[test]
fn local_color_table_replaces_the_global_one() {
    assert_eq!(
        still(&[
            &screen(2, 1),
            &descriptor([0, 0, 2, 1], false, &OTHERS),
            &[2],
            &blocks(&pack(2, &[4, 1, 0, 5])),
        ]),
        Some(pixels("y w"))
    );
}

#[test]
fn image_without_a_global_table_uses_its_local_table() {
    assert_eq!(
        still(&[
            &header(*b"GIF89a", 2, 1, &[]),
            &descriptor([0, 0, 2, 1], false, &OTHERS),
            &[2],
            &blocks(&pack(2, &[4, 0, 1, 5])),
        ]),
        Some(pixels("w y"))
    );
}

#[test]
fn image_without_any_color_table_is_rejected() {
    assert_eq!(
        still(&[
            &header(*b"GIF89a", 2, 1, &[]),
            &frame([0, 0, 2, 1], &[0, 0])
        ]),
        None
    );
}

#[test]
fn every_legal_minimum_code_size_is_read() {
    let grays: Vec<[u8; 3]> = (0..=255).map(|level| [level; 3]).collect();
    for minimum in 2..=8 {
        let top = (1_u16 << minimum) - 1;
        assert_eq!(
            decode(
                &file(&[
                    &header(*b"GIF89a", 3, 1, &grays),
                    &coded(
                        [0, 0, 3, 1],
                        minimum,
                        &compress(minimum, &[0, top as u8, 1])
                    ),
                ]),
                4096
            )
            .map(|image| image.pixels),
            Some(
                [
                    [0, 0, 0, 255],
                    [top as u8, top as u8, top as u8, 255],
                    [1, 1, 1, 255]
                ]
                .concat()
            ),
            "minimum code size {minimum}"
        );
    }
}

#[test]
fn minimum_code_size_below_two_is_rejected() {
    assert_eq!(
        still(&[&screen(1, 1), &coded([0, 0, 1, 1], 1, &[2, 1, 3])]),
        None
    );
}

#[test]
fn minimum_code_size_above_eight_is_rejected() {
    assert_eq!(
        still(&[&screen(1, 1), &coded([0, 0, 1, 1], 9, &[512, 1, 513])]),
        None
    );
}

#[test]
fn compressed_strings_are_written_out() {
    let indices: Vec<u8> = (0..40).map(|index| [1, 2, 1, 3][index % 4]).collect();
    assert_eq!(
        still(&[&screen(8, 5), &frame([0, 0, 8, 5], &indices)]),
        Some(pixels(&"rgrb".repeat(10)))
    );
}

#[test]
fn code_for_the_entry_being_made_repeats_the_previous_string() {
    assert_eq!(
        still(&[&screen(3, 1), &coded([0, 0, 3, 1], 2, &[4, 1, 6, 5])]),
        Some(pixels("r r r"))
    );
}

#[test]
fn clear_code_restarts_the_table_and_the_code_size() {
    assert_eq!(
        still(&[
            &screen(10, 1),
            &coded([0, 0, 10, 1], 2, &[4, 1, 2, 3, 1, 2, 3, 4, 3, 2, 6, 5]),
        ]),
        Some(pixels("r g b r g b b g b g"))
    );
}

#[test]
fn table_stays_full_until_a_clear_code() {
    let literals: Vec<u16> = (0..4093).map(|index| index % 3).collect();
    let codes = [&[4][..], &literals, &[4095, 4, 3, 5]].concat();
    let expected: Vec<u8> = literals
        .iter()
        .map(|&index| index as u8)
        .chain([literals[4089] as u8, literals[4090] as u8, 3])
        .collect();
    assert_eq!(
        still(&[&screen(64, 64), &coded([0, 0, 64, 64], 2, &codes)]),
        Some(
            expected
                .iter()
                .flat_map(|&index| [PALETTE[usize::from(index)], [255; 3]].concat()[..4].to_vec())
                .collect()
        )
    );
}

#[test]
fn long_strings_cross_the_decoding_buffer() {
    let codes: Vec<u16> = [4, 1].into_iter().chain(6..430).collect();
    assert_eq!(
        still(&[&screen(300, 300), &coded([0, 0, 300, 300], 2, &codes)]),
        Some(pixels(&"r".repeat(90000)))
    );
}

#[test]
fn compressed_frame_larger_than_the_decoding_buffer_keeps_its_pixels() {
    let indices: Vec<u8> = (0..400 * 300)
        .map(|index| ((index % 400 / 7 + index / 400 / 5) % 4) as u8)
        .collect();
    assert_eq!(
        still(&[&screen(400, 300), &frame([0, 0, 400, 300], &indices)]),
        Some(
            indices
                .iter()
                .flat_map(|&index| [PALETTE[usize::from(index)], [255; 3]].concat()[..4].to_vec())
                .collect()
        )
    );
}

#[test]
fn data_that_ends_early_leaves_the_rest_of_the_frame_untouched() {
    assert_eq!(
        still(&[&screen(3, 2), &coded([0, 0, 3, 2], 2, &[4, 1, 2, 1, 2])]),
        Some(pixels("r g r g . ."))
    );
}

#[test]
fn data_without_an_end_code_is_decoded() {
    assert_eq!(
        still(&[&screen(3, 1), &coded([0, 0, 3, 1], 2, &[4, 1, 2, 3])]),
        Some(pixels("r g b"))
    );
}

#[test]
fn codes_after_the_last_pixel_are_ignored() {
    assert_eq!(
        still(&[
            &screen(3, 1),
            &coded([0, 0, 3, 1], 2, &[4, 1, 2, 3, 1, 1, 5])
        ]),
        Some(pixels("r g b"))
    );
}

#[test]
fn frame_whose_data_ends_at_once_draws_nothing() {
    assert_eq!(
        still(&[&screen(2, 1), &coded([0, 0, 2, 1], 2, &[4, 5])]),
        Some(pixels(". ."))
    );
}

#[test]
fn code_past_the_next_table_entry_is_rejected() {
    assert_eq!(
        still(&[&screen(3, 1), &coded([0, 0, 3, 1], 2, &[4, 1, 7, 5])]),
        None
    );
}

#[test]
fn first_code_after_a_clear_code_must_be_a_color() {
    assert_eq!(
        still(&[&screen(3, 1), &coded([0, 0, 3, 1], 2, &[4, 6, 5])]),
        None
    );
}

#[test]
fn color_index_past_the_table_is_rejected() {
    assert_eq!(
        still(&[
            &header(*b"GIF89a", 2, 1, &PALETTE[..2]),
            &frame([0, 0, 2, 1], &[0, 3])
        ]),
        None
    );
}

#[test]
fn transparent_index_past_the_table_is_allowed() {
    assert_eq!(
        still(&[
            &header(*b"GIF89a", 2, 1, &PALETTE[..2]),
            &control(0, 0, Some(3)),
            &frame([0, 0, 2, 1], &[1, 3]),
        ]),
        Some(pixels("r ."))
    );
}

#[test]
fn index_past_the_table_beside_a_transparent_index_is_rejected() {
    assert_eq!(
        still(&[
            &header(*b"GIF89a", 2, 1, &PALETTE[..2]),
            &control(0, 0, Some(2)),
            &frame([0, 0, 2, 1], &[2, 3]),
        ]),
        None
    );
}

#[test]
fn transparent_color_leaves_the_screen_below_it() {
    assert_eq!(
        shown(&file(&[
            &screen(2, 1),
            &frame([0, 0, 2, 1], &[1, 1]),
            &control(0, 0, Some(1)),
            &frame([0, 0, 2, 1], &[2, 1]),
        ]))[1],
        pixels("g r")
    );
}

#[test]
fn graphic_control_applies_only_to_the_next_image() {
    assert_eq!(
        shown(&file(&[
            &screen(2, 1),
            &control(0, 0, Some(1)),
            &frame([0, 0, 2, 1], &[1, 2]),
            &frame([0, 0, 2, 1], &[1, 1]),
        ]))[1],
        pixels("r r")
    );
}

#[test]
fn graphic_control_shorter_than_four_bytes_is_rejected() {
    assert_eq!(
        still(&[
            &screen(1, 1),
            &[0x21, 0xF9, 3, 0, 0, 0, 0],
            &frame([0, 0, 1, 1], &[1]),
        ]),
        None
    );
}

#[test]
fn comment_extension_is_skipped() {
    assert_eq!(
        still(&[
            &screen(1, 1),
            &[&[0x21, 0xFE][..], &blocks(b"made by hand")].concat(),
            &frame([0, 0, 1, 1], &[1]),
        ]),
        Some(pixels("r"))
    );
}

#[test]
fn plain_text_extension_is_skipped() {
    assert_eq!(
        still(&[
            &screen(1, 1),
            &[&[0x21, 0x01, 12][..], &[0; 12], &blocks(b"text")].concat(),
            &frame([0, 0, 1, 1], &[1]),
        ]),
        Some(pixels("r"))
    );
}

#[test]
fn unknown_application_extension_is_skipped() {
    assert_eq!(
        still(&[
            &screen(1, 1),
            &application(b"XMP DataXMP", &[1, 2, 3]),
            &frame([0, 0, 1, 1], &[1]),
        ]),
        Some(pixels("r"))
    );
}

#[test]
fn block_that_is_no_extension_image_or_trailer_is_rejected() {
    assert_eq!(
        still(&[&screen(1, 1), &[0x00], &frame([0, 0, 1, 1], &[1])]),
        None
    );
}

#[test]
fn file_without_an_image_gives_no_image() {
    assert_eq!(still(&[&screen(1, 1)]), None);
}

#[test]
fn file_cut_anywhere_before_the_end_of_the_first_image_is_rejected() {
    let cut = (0..STILL.len() - 1).find(|&length| decode(&STILL[..length], 4096).is_some());
    assert_eq!(cut, None);
}

#[test]
fn first_image_needs_no_trailer() {
    assert_eq!(
        decode(&STILL[..STILL.len() - 1], 4096).map(|image| image.pixels),
        Some(STILL_PIXELS.to_vec())
    );
}

#[test]
fn screen_wider_than_the_limit_is_rejected() {
    assert_eq!(
        decode(&file(&[&screen(11, 1), &frame([0, 0, 1, 1], &[1])]), 10),
        None
    );
}

#[test]
fn screen_taller_than_the_limit_is_rejected() {
    assert_eq!(
        decode(&file(&[&screen(1, 11), &frame([0, 0, 1, 1], &[1])]), 10),
        None
    );
}

#[test]
fn screen_as_large_as_the_limit_is_decoded() {
    assert_eq!(
        decode(&file(&[&screen(10, 10), &frame([0, 0, 1, 1], &[1])]), 10)
            .map(|image| [image.width, image.height]),
        Some([10, 10])
    );
}

#[test]
fn screen_without_width_is_rejected() {
    assert_eq!(still(&[&screen(0, 1), &frame([0, 0, 1, 1], &[1])]), None);
}

#[test]
fn screen_without_height_is_rejected() {
    assert_eq!(still(&[&screen(1, 0), &frame([0, 0, 1, 1], &[1])]), None);
}

#[test]
fn frame_without_width_is_rejected() {
    assert_eq!(
        still(&[&screen(1, 1), &coded([0, 0, 0, 1], 2, &[4, 5])]),
        None
    );
}

#[test]
fn frame_without_height_is_rejected() {
    assert_eq!(
        still(&[&screen(1, 1), &coded([0, 0, 1, 0], 2, &[4, 5])]),
        None
    );
}

#[test]
fn screen_starts_transparent_around_the_first_frame() {
    assert_eq!(
        still(&[&screen(3, 2), &frame([1, 1, 1, 1], &[3])]),
        Some(pixels(". . . . b ."))
    );
}

#[test]
fn frame_past_the_screen_is_clipped() {
    assert_eq!(
        still(&[&screen(2, 2), &frame([1, 1, 2, 2], &[1, 2, 3, 1])]),
        Some(pixels(". . . r"))
    );
}

#[test]
fn frame_right_of_the_screen_draws_nothing() {
    assert_eq!(
        still(&[&screen(2, 1), &frame([2, 0, 1, 1], &[1])]),
        Some(pixels(". ."))
    );
}

#[test]
fn frame_below_the_screen_draws_nothing() {
    assert_eq!(
        still(&[&screen(2, 1), &frame([0, 1, 1, 1], &[1])]),
        Some(pixels(". ."))
    );
}

#[test]
fn frames_match_the_coalesced_frames_of_imagemagick() {
    assert_eq!(shown(ANIMATION), ANIMATION_SCREENS.map(pixels).to_vec());
}

#[test]
fn decode_gives_the_first_frame_of_an_animation() {
    assert_eq!(
        decode(ANIMATION, 4096).map(|image| image.pixels),
        Some(pixels(ANIMATION_SCREENS[0]))
    );
}

#[test]
fn unspecified_disposal_keeps_the_frame() {
    assert_eq!(disposed(0)[1], pixels("r g"));
}

#[test]
fn kept_frame_stays_under_the_next_one() {
    assert_eq!(disposed(1)[1], pixels("r g"));
}

#[test]
fn undefined_disposal_values_keep_the_frame() {
    assert_eq!(
        (4..8)
            .map(|disposal| disposed(disposal)[1].clone())
            .collect::<Vec<_>>(),
        vec![pixels("r g"); 4]
    );
}

#[test]
fn restore_to_background_clears_the_frame_to_transparent() {
    assert_eq!(disposed(2)[1], pixels(". g"));
}

#[test]
fn restore_to_previous_brings_back_the_screen_under_the_frame() {
    assert_eq!(
        shown(&file(&[
            &screen(2, 1),
            &frame([0, 0, 2, 1], &[1, 1]),
            &control(3, 0, None),
            &frame([0, 0, 1, 1], &[2]),
            &frame([1, 0, 1, 1], &[3]),
        ]))[2],
        pixels("r b")
    );
}

#[test]
fn restore_to_previous_after_the_first_frame_leaves_the_screen_transparent() {
    assert_eq!(disposed(3)[1], pixels(". g"));
}

#[test]
fn restore_to_background_clears_only_the_visible_part_of_a_clipped_frame() {
    assert_eq!(
        shown(&file(&[
            &screen(2, 1),
            &frame([0, 0, 2, 1], &[1, 1]),
            &control(2, 0, None),
            &frame([1, 0, 2, 1], &[2, 2]),
            &frame([0, 0, 1, 1], &[3]),
        ]))[2],
        pixels("b .")
    );
}

#[test]
fn restore_to_previous_restores_only_the_visible_part_of_a_clipped_frame() {
    assert_eq!(
        shown(&file(&[
            &screen(2, 2),
            &frame([0, 0, 2, 2], &[1, 1, 1, 1]),
            &control(3, 0, None),
            &frame([1, 1, 2, 2], &[2, 2, 2, 2]),
            &frame([0, 0, 1, 1], &[3]),
        ]))[2],
        pixels("b r r r")
    );
}

#[test]
fn delay_is_read_in_hundredths_of_a_second() {
    assert_eq!(
        delays(&file(&[
            &screen(1, 1),
            &control(0, 7, None),
            &frame([0, 0, 1, 1], &[1]),
        ])),
        [70]
    );
}

#[test]
fn delay_under_twenty_milliseconds_becomes_one_hundred() {
    assert_eq!(
        delays(&file(&[
            &screen(1, 1),
            &control(0, 0, None),
            &frame([0, 0, 1, 1], &[1]),
            &control(0, 1, None),
            &frame([0, 0, 1, 1], &[1]),
            &control(0, 2, None),
            &frame([0, 0, 1, 1], &[1]),
        ])),
        [100, 100, 20]
    );
}

#[test]
fn frame_without_graphic_control_waits_one_hundred_milliseconds() {
    assert_eq!(
        delays(&file(&[&screen(1, 1), &frame([0, 0, 1, 1], &[1])])),
        [100]
    );
}

#[test]
fn file_without_a_loop_count_plays_once() {
    assert_eq!(
        repeat(&file(&[&screen(1, 1), &frame([0, 0, 1, 1], &[1])])),
        Repeat::Times(1)
    );
}

#[test]
fn loop_count_of_zero_loops_forever() {
    assert_eq!(
        repeat(&file(&[
            &screen(1, 1),
            &netscape(0),
            &frame([0, 0, 1, 1], &[1])
        ])),
        Repeat::Forever
    );
}

#[test]
fn loop_count_adds_repetitions_to_the_first_play() {
    assert_eq!(
        repeat(&file(&[
            &screen(1, 1),
            &netscape(3),
            &frame([0, 0, 1, 1], &[1])
        ])),
        Repeat::Times(4)
    );
}

#[test]
fn imagemagick_animation_reads_its_loop_count() {
    assert_eq!(repeat(ANIMATION), Repeat::Times(2));
}

#[test]
fn animexts_extension_is_read_as_a_loop_count() {
    assert_eq!(
        repeat(&file(&[
            &screen(1, 1),
            &application(b"ANIMEXTS1.0", &[1, 0, 0]),
            &frame([0, 0, 1, 1], &[1]),
        ])),
        Repeat::Forever
    );
}

#[test]
fn netscape_sub_block_other_than_the_loop_count_is_ignored() {
    assert_eq!(
        repeat(&file(&[
            &screen(1, 1),
            &application(b"NETSCAPE2.0", &[2, 0, 0, 1, 0]),
            &frame([0, 0, 1, 1], &[1]),
        ])),
        Repeat::Times(1)
    );
}

#[test]
fn loop_count_in_another_application_extension_is_ignored() {
    assert_eq!(
        repeat(&file(&[
            &screen(1, 1),
            &application(b"XMP DataXMP", &[1, 0, 0]),
            &frame([0, 0, 1, 1], &[1]),
        ])),
        Repeat::Times(1)
    );
}

#[test]
fn imagemagick_animation_reads_its_delays() {
    assert_eq!(delays(ANIMATION), [50; 4]);
}

#[test]
fn frames_end_at_the_trailer() {
    let data = [
        file(&[&screen(1, 1), &frame([0, 0, 1, 1], &[1])]),
        frame([0, 0, 1, 1], &[2]),
    ]
    .concat();
    assert_eq!(shown(&data), [pixels("r")]);
}

#[test]
fn frames_end_at_a_damaged_frame() {
    assert_eq!(
        shown(&file(&[
            &screen(1, 1),
            &frame([0, 0, 1, 1], &[1]),
            &coded([0, 0, 1, 1], 2, &[4, 7]),
            &frame([0, 0, 1, 1], &[2]),
        ])),
        [pixels("r")]
    );
}

#[test]
fn frames_stay_ended_after_the_trailer() {
    let data = [
        file(&[&screen(1, 1), &frame([0, 0, 1, 1], &[1])]),
        frame([0, 0, 1, 1], &[2]),
    ]
    .concat();
    let mut frames = frames(&data, 4096).unwrap();
    while frames.advance().is_some() {}
    assert_eq!(frames.advance(), None);
}

#[test]
fn frames_reject_data_that_is_no_gif() {
    assert!(frames(b"not an image", 4096).is_none());
}

#[test]
fn frames_reject_a_cut_global_table() {
    assert!(frames(&screen(1, 1)[..15], 4096).is_none());
}

#[test]
fn count_names_the_images_of_the_file() {
    let data = file(&[
        &screen(1, 1),
        &netscape(0),
        &frame([0, 0, 1, 1], &[1]),
        &descriptor([0, 0, 1, 1], false, &OTHERS),
        &[2],
        &blocks(&pack(2, &[4, 1, 5])),
    ]);
    assert_eq!(frames(&data, 4096).map(|frames| frames.count()), Some(2));
}

#[test]
fn count_stops_at_a_cut_image() {
    let data = file(&[
        &screen(1, 1),
        &frame([0, 0, 1, 1], &[1]),
        &frame([0, 0, 1, 1], &[1]),
    ]);
    assert_eq!(
        frames(&data[..data.len() - 3], 4096).map(|frames| frames.count()),
        Some(1)
    );
}
