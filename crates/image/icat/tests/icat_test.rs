#![cfg(unix)]

use std::fs::File;
use std::process::Command;

use dartel_base64 as base64;
use dartel_icat::{Error, LARGEST, Window, render};
use dartel_pty::{Pty, Size};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const SQUARE: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x26, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4C,
    0x1A, 0x00, 0x00, 0x00, 0x2F, 0x01, 0x40, 0x00, 0x00, 0x17, 0x70, 0x10, 0x98, 0x43, 0xC0, 0x14,
    0x66, 0xFE, 0x83, 0x1B, 0x08, 0x24, 0x6D, 0xF1, 0xB6, 0x3F, 0xA2, 0xFF, 0xF1, 0x00,
];
const NINE: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x1E, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4C,
    0x11, 0x00, 0x00, 0x00, 0x2F, 0x08, 0x00, 0x00, 0x00, 0x07, 0x50, 0xA0, 0x82, 0x14, 0xAC, 0xFF,
    0x81, 0x88, 0xE8, 0x7F, 0x00, 0x00,
];
const WIDE: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4C,
    0x17, 0x00, 0x00, 0x00, 0x2F, 0x00, 0x10, 0x00, 0x00, 0x07, 0x50, 0xA0, 0x82, 0x14, 0xAC, 0xFF,
    0x01, 0x20, 0x21, 0xFC, 0x7F, 0xAF, 0x45, 0xF4, 0x3F, 0xFD, 0x03, 0x00,
];
const TALL: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x24, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4C,
    0x17, 0x00, 0x00, 0x00, 0x2F, 0x00, 0x00, 0x00, 0x04, 0x07, 0x50, 0xA0, 0x82, 0x14, 0xAC, 0xFF,
    0x01, 0x00, 0x45, 0xFA, 0xFF, 0x9F, 0x22, 0xFA, 0x1F, 0xFA, 0x0F, 0x00,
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

fn header(width: u32, height: u32) -> Vec<u8> {
    [
        &width.to_be_bytes()[..],
        &height.to_be_bytes(),
        &[8, 0, 0, 0, 0],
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

fn outline(width: u32, height: u32) -> Vec<u8> {
    file(&[(b"IHDR", &header(width, height))])
}

fn gray(width: u32, height: u32, level: u8) -> Vec<u8> {
    file(&[
        (b"IHDR", &header(width, height)),
        (
            b"IDAT",
            &stored(
                &[&[0][..], &vec![level; width as usize]]
                    .concat()
                    .repeat(height as usize),
            ),
        ),
        (b"IEND", &[]),
    ])
}

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    [
        &[0xFF, marker][..],
        &((payload.len() + 2) as u16).to_be_bytes(),
        payload,
    ]
    .concat()
}

fn jpeg_header(width: u16, height: u16) -> Vec<u8> {
    let counts = |length: usize, count: u8| -> Vec<u8> {
        (1..=16)
            .map(|index| if index == length { count } else { 0 })
            .collect()
    };
    [
        &[0xFF, 0xD8][..],
        &segment(0xDB, &[&[0][..], &[1; 64]].concat()),
        &segment(
            0xC4,
            &[
                &[0x00][..],
                &counts(4, 12),
                &(0..12).collect::<Vec<u8>>(),
                &[0x10],
                &counts(8, 1),
                &[0],
            ]
            .concat(),
        ),
        &segment(
            0xC0,
            &[
                &[8][..],
                &height.to_be_bytes(),
                &width.to_be_bytes(),
                &[1, 1, 0x11, 0],
            ]
            .concat(),
        ),
    ]
    .concat()
}

fn flat_jpeg(width: u16, height: u16) -> Vec<u8> {
    let blocks = usize::from(width.div_ceil(8)) * usize::from(height.div_ceil(8));
    let bits = ["100010000000000000000", &"000000000000".repeat(blocks - 1)].concat();
    let padded = format!("{bits}{}", "1".repeat((8 - bits.len() % 8) % 8));
    let data: Vec<u8> = padded
        .as_bytes()
        .chunks(8)
        .map(|chunk| {
            chunk
                .iter()
                .fold(0, |byte, &bit| byte << 1 | u8::from(bit == b'1'))
        })
        .collect();
    [
        jpeg_header(width, height),
        segment(0xDA, &[1, 1, 0, 0, 63, 0]),
        data,
        vec![0xFF, 0xD9],
    ]
    .concat()
}

fn canvas(width: u32, height: u32) -> Vec<u8> {
    [
        &b"RIFF"[..],
        &[0; 4],
        b"WEBPVP8X",
        &10_u32.to_le_bytes(),
        &[0; 4],
        &(width - 1).to_le_bytes()[..3],
        &(height - 1).to_le_bytes()[..3],
    ]
    .concat()
}

fn riff_chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
    [
        kind,
        &(data.len() as u32).to_le_bytes(),
        data,
        &[0][..data.len() & 1],
    ]
    .concat()
}

fn movie(loops: u16, frames: &[(u8, u32, &[u8])]) -> Vec<u8> {
    let shown: Vec<u8> = frames
        .iter()
        .flat_map(|&(top, duration, file)| {
            riff_chunk(
                b"ANMF",
                &[
                    &[0, 0, 0, top / 2, 0, 0, 8, 0, 0, 0, 0, 0][..],
                    &duration.to_le_bytes()[..3],
                    &[0],
                    &file[12..],
                ]
                .concat(),
            )
        })
        .collect();
    let body = [
        riff_chunk(b"VP8X", &[0x12, 0, 0, 0, 8, 0, 0, 2, 0, 0]),
        riff_chunk(b"ANIM", &[&[0; 4][..], &loops.to_le_bytes()].concat()),
        shown,
    ]
    .concat();
    [
        &b"RIFF"[..],
        &(body.len() as u32 + 4).to_le_bytes(),
        b"WEBP",
        &body,
    ]
    .concat()
}

fn window(cols: u16, width: u16) -> Option<Window> {
    Window::new(cols, width)
}

fn commands(output: &[u8]) -> Vec<(String, Vec<u8>)> {
    String::from_utf8_lossy(output)
        .trim_matches(['\r', '\n'])
        .split_terminator("\x1b\\")
        .map(|command| {
            let command = command.strip_prefix("\x1b_G").unwrap();
            let (control, data) = command.split_once(';').unwrap_or((command, ""));
            (control.to_owned(), data.as_bytes().to_vec())
        })
        .collect()
}

fn blocks(data: &[u8]) -> Vec<u8> {
    data.chunks(255)
        .flat_map(|chunk| [&[chunk.len() as u8][..], chunk].concat())
        .chain([0])
        .collect()
}

fn pack(codes: &[u16]) -> Vec<u8> {
    let (mut next, mut size, mut first) = (6_u16, 3_u32, true);
    let (mut bytes, mut hold, mut count) = (Vec::new(), 0_u32, 0_u32);
    for &code in codes {
        hold |= u32::from(code) << count;
        count += size;
        while count >= 8 {
            bytes.push(hold as u8);
            hold >>= 8;
            count -= 8;
        }
        if !(4..=5).contains(&code) {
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

fn picture(rect: [u16; 4], index: u16) -> Vec<u8> {
    let count = usize::from(rect[2]) * usize::from(rect[3]);
    [
        &[0x2C][..],
        &rect.map(u16::to_le_bytes).concat(),
        &[0, 2],
        &blocks(&pack(&[&[4][..], &vec![index; count], &[5]].concat())),
    ]
    .concat()
}

fn delay(hundredths: u16) -> Vec<u8> {
    [&[0x21, 0xF9, 4, 0][..], &hundredths.to_le_bytes(), &[0, 0]].concat()
}

fn netscape(count: u16) -> Vec<u8> {
    [
        &[0x21, 0xFF, 11][..],
        b"NETSCAPE2.0",
        &[3, 1],
        &count.to_le_bytes(),
        &[0],
    ]
    .concat()
}

fn gif(width: u16, height: u16, parts: &[&[u8]]) -> Vec<u8> {
    [
        &b"GIF89a"[..],
        &width.to_le_bytes(),
        &height.to_le_bytes(),
        &[0x81, 0, 0, 0, 0, 0, 7, 7, 7, 255, 0, 0, 0, 0, 255],
        &parts.concat(),
        &[0x3B],
    ]
    .concat()
}

fn payloads(data: &[u8], window: Option<Window>) -> Vec<Vec<u8>> {
    commands(&render(data, window).unwrap())
        .into_iter()
        .fold(Vec::new(), |mut payloads: Vec<Vec<u8>>, (control, data)| {
            if control.starts_with("a=") {
                payloads.push(data);
            } else {
                payloads.last_mut().unwrap().extend_from_slice(&data);
            }
            payloads
        })
        .iter()
        .map(|text| base64::decode(text).unwrap_or_default())
        .collect()
}

fn controls(data: &[u8], window: Option<Window>) -> Vec<String> {
    commands(&render(data, window).unwrap())
        .into_iter()
        .map(|(control, _)| control)
        .collect()
}

fn payload(data: &[u8], window: Option<Window>) -> Vec<u8> {
    base64::decode(
        &commands(&render(data, window).unwrap())
            .into_iter()
            .flat_map(|(_, data)| data)
            .collect::<Vec<u8>>(),
    )
    .unwrap()
}

#[test]
fn png_wider_than_the_window_is_fitted_to_its_columns() {
    assert_eq!(
        controls(&outline(81, 1), window(10, 80)),
        ["a=T,q=2,f=100,c=10,m=0"]
    );
}

#[test]
fn window_without_columns_is_unknown() {
    assert_eq!(window(0, 80), None);
}

#[test]
fn window_narrower_in_pixels_than_in_columns_is_unknown() {
    assert_eq!(window(80, 79), None);
}

#[test]
fn file_that_is_no_terminal_has_no_window() {
    assert_eq!(Window::of(File::open("/dev/null").unwrap()), None);
}

#[test]
fn terminal_reports_its_window() {
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg("read line");
    let pty = Pty::spawn(
        command,
        Size {
            lines: 24,
            cols: 80,
            width: 800,
            height: 480,
        },
    )
    .unwrap();
    assert_eq!(Window::of(pty.reader().unwrap()), window(80, 800));
}

#[test]
fn file_in_an_unknown_format_is_rejected() {
    assert_eq!(render(b"not an image", None), Err(Error::Format));
}

#[test]
fn png_is_sent_as_it_is() {
    assert_eq!(payload(&outline(5, 5), None), outline(5, 5));
}

#[test]
fn png_is_shown_and_never_answered() {
    assert_eq!(controls(&outline(5, 5), None), ["a=T,q=2,f=100,m=0"]);
}

#[test]
fn image_starts_at_the_first_column() {
    assert_eq!(render(&outline(5, 5), None).unwrap()[0], b'\r');
}

#[test]
fn image_without_a_known_window_ends_with_a_newline() {
    assert_eq!(render(&outline(5, 5), None).unwrap().last(), Some(&b'\n'));
}

#[test]
fn image_narrower_than_the_window_ends_with_a_newline() {
    assert_eq!(
        render(&outline(72, 1), window(10, 80)).unwrap().last(),
        Some(&b'\n')
    );
}

#[test]
fn image_that_reaches_the_last_column_ends_without_a_newline() {
    assert_eq!(
        render(&outline(73, 1), window(10, 80)).unwrap().last(),
        Some(&b'\\')
    );
}

#[test]
fn png_as_wide_as_the_window_keeps_its_size() {
    assert_eq!(
        controls(&outline(80, 1), window(10, 80)),
        ["a=T,q=2,f=100,m=0"]
    );
}

#[test]
fn png_wider_than_the_window_ends_without_a_newline() {
    assert_eq!(
        render(&outline(81, 1), window(10, 80)).unwrap().last(),
        Some(&b'\\')
    );
}

#[test]
fn long_payload_is_split_into_chunks_of_4096_characters() {
    let data = [outline(5, 5), vec![0; 6117]].concat();
    assert_eq!(
        commands(&render(&data, None).unwrap())
            .iter()
            .map(|(control, data)| (control.as_str(), data.len()))
            .collect::<Vec<_>>(),
        [("a=T,q=2,f=100,m=1", 4096), ("m=1", 4096), ("m=0", 8)]
    );
}

#[test]
fn chunks_join_into_the_payload() {
    let data = [outline(5, 5), vec![0; 6117]].concat();
    assert_eq!(payload(&data, None), data);
}

#[test]
fn image_wider_than_the_largest_size_is_rejected() {
    assert_eq!(render(&outline(LARGEST + 1, 1), None), Err(Error::Large));
}

#[test]
fn image_taller_than_the_largest_size_is_rejected() {
    assert_eq!(render(&outline(1, LARGEST + 1), None), Err(Error::Large));
}

#[test]
fn damaged_png_past_the_terminal_limit_is_rejected() {
    assert_eq!(render(&outline(5000, 2), None), Err(Error::Damaged));
}

#[test]
fn png_wider_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(
        controls(&gray(5000, 2, 7), None),
        [
            "a=T,q=2,f=32,s=4096,v=1,m=1",
            "m=1",
            "m=1",
            "m=1",
            "m=1",
            "m=0"
        ]
    );
}

#[test]
fn png_taller_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(
        controls(&gray(2, 5000, 7), None)[0],
        "a=T,q=2,f=32,s=1,v=4096,m=1"
    );
}

#[test]
fn large_png_is_shrunk_to_the_width_of_the_window() {
    assert_eq!(
        controls(&gray(5000, 2, 7), window(100, 1000))[0],
        "a=T,q=2,f=32,s=1000,v=1,m=1"
    );
}

#[test]
fn large_png_in_a_window_wider_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(
        controls(&gray(5000, 2, 7), window(500, 5000))[0],
        "a=T,q=2,f=32,s=4096,v=1,m=1"
    );
}

#[test]
fn shrunk_png_is_sent_as_rgba_pixels() {
    assert_eq!(
        payload(&gray(5000, 2, 7), window(100, 1000)),
        [7, 7, 7, 255].repeat(1000)
    );
}

#[test]
fn shrunk_png_that_reaches_the_last_column_ends_without_a_newline() {
    assert_eq!(
        render(&gray(5000, 2, 7), window(100, 1000)).unwrap().last(),
        Some(&b'\\')
    );
}

#[test]
fn shrunk_png_narrower_than_the_window_ends_with_a_newline() {
    assert_eq!(
        render(&gray(2, 5000, 7), window(100, 1000)).unwrap().last(),
        Some(&b'\n')
    );
}

#[test]
fn gif_is_sent_as_rgba_pixels_at_its_own_size() {
    assert_eq!(
        controls(&gif(3, 2, &[&picture([0, 0, 3, 2], 1)]), None),
        ["a=T,q=2,f=32,s=3,v=2,m=0"]
    );
}

#[test]
fn gif_pixels_are_sent_as_they_were_decoded() {
    assert_eq!(
        payload(&gif(3, 2, &[&picture([0, 0, 3, 2], 1)]), None),
        [7, 7, 7, 255].repeat(6)
    );
}

#[test]
fn gif_as_wide_as_the_window_keeps_its_size() {
    assert_eq!(
        controls(&gif(80, 1, &[&picture([0, 0, 80, 1], 1)]), window(10, 80)),
        ["a=T,q=2,f=32,s=80,v=1,m=0"]
    );
}

#[test]
fn gif_wider_than_the_window_is_shrunk_to_it() {
    assert_eq!(
        controls(&gif(100, 2, &[&picture([0, 0, 100, 2], 2)]), window(10, 80)),
        ["a=T,q=2,f=32,s=80,v=1,m=0"]
    );
}

#[test]
fn shrunk_gif_keeps_its_colors() {
    assert_eq!(
        payload(&gif(100, 2, &[&picture([0, 0, 100, 2], 2)]), window(10, 80)),
        [255, 0, 0, 255].repeat(80)
    );
}

#[test]
fn gif_taller_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(
        controls(&gif(1, 5000, &[&picture([0, 0, 1, 5000], 1)]), None)[0],
        "a=T,q=2,f=32,s=1,v=4096,m=1"
    );
}

#[test]
fn damaged_gif_is_rejected() {
    assert_eq!(render(&gif(2, 2, &[]), None), Err(Error::Damaged));
}

#[test]
fn gif_wider_than_the_largest_size_is_rejected() {
    assert_eq!(
        render(&gif(16385, 1, &[&picture([0, 0, 1, 1], 1)]), None),
        Err(Error::Large)
    );
}

#[test]
fn animation_is_sent_as_a_placement_its_frames_and_a_start() {
    assert_eq!(
        controls(
            &gif(
                2,
                1,
                &[
                    &netscape(0),
                    &delay(7),
                    &picture([0, 0, 2, 1], 1),
                    &delay(3),
                    &picture([1, 0, 1, 1], 2),
                ]
            ),
            None
        ),
        [
            "a=T,q=2,f=32,s=2,v=1,I=1,m=0",
            "a=a,q=2,I=1,r=1,z=70",
            "a=f,q=2,f=32,s=2,v=1,I=1,X=1,z=30,m=0",
            "a=a,q=2,I=1,s=3,v=1",
        ]
    );
}

#[test]
fn animation_frames_hold_the_whole_screen() {
    assert_eq!(
        payloads(
            &gif(
                2,
                1,
                &[&picture([0, 0, 2, 1], 1), &picture([1, 0, 1, 1], 2)]
            ),
            None
        ),
        [
            [7, 7, 7, 255, 7, 7, 7, 255].to_vec(),
            Vec::new(),
            [7, 7, 7, 255, 255, 0, 0, 255].to_vec(),
            Vec::new(),
        ]
    );
}

#[test]
fn animation_without_a_loop_count_plays_once() {
    assert_eq!(
        controls(
            &gif(
                1,
                1,
                &[&picture([0, 0, 1, 1], 1), &picture([0, 0, 1, 1], 2)]
            ),
            None
        )
        .last()
        .map(String::as_str),
        Some("a=a,q=2,I=1,s=3,v=2")
    );
}

#[test]
fn animation_with_a_loop_count_plays_the_loops_after_the_first_pass() {
    assert_eq!(
        controls(
            &gif(
                1,
                1,
                &[
                    &netscape(2),
                    &picture([0, 0, 1, 1], 1),
                    &picture([0, 0, 1, 1], 2)
                ]
            ),
            None
        )
        .last()
        .map(String::as_str),
        Some("a=a,q=2,I=1,s=3,v=4")
    );
}

#[test]
fn animation_frames_are_shrunk_to_the_size_of_the_first() {
    assert_eq!(
        controls(
            &gif(
                100,
                2,
                &[&picture([0, 0, 100, 2], 1), &picture([0, 0, 1, 1], 2)]
            ),
            window(10, 80)
        ),
        [
            "a=T,q=2,f=32,s=80,v=1,I=1,m=0",
            "a=a,q=2,I=1,r=1,z=100",
            "a=f,q=2,f=32,s=80,v=1,I=1,X=1,z=100,m=0",
            "a=a,q=2,I=1,s=3,v=2",
        ]
    );
}

#[test]
fn animation_ends_with_one_newline_after_its_last_command() {
    let output = render(
        &gif(
            1,
            1,
            &[&picture([0, 0, 1, 1], 1), &picture([0, 0, 1, 1], 2)],
        ),
        None,
    )
    .unwrap();
    assert_eq!(
        (
            output.ends_with(b"v=2\x1b\\\n"),
            output.iter().position(|&byte| byte == b'\n')
        ),
        (true, Some(output.len() - 1))
    );
}

#[test]
fn animation_that_reaches_the_last_column_ends_without_a_newline() {
    assert_eq!(
        render(
            &gif(
                80,
                1,
                &[&picture([0, 0, 80, 1], 1), &picture([0, 0, 1, 1], 2)]
            ),
            window(10, 80)
        )
        .unwrap()
        .last(),
        Some(&b'\\')
    );
}

#[test]
fn animation_whose_first_frame_is_damaged_is_rejected() {
    assert_eq!(
        render(
            &gif(
                1,
                1,
                &[
                    &[
                        &[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2][..],
                        &blocks(&pack(&[4, 7]))
                    ]
                    .concat(),
                    &picture([0, 0, 1, 1], 2)
                ]
            ),
            None
        ),
        Err(Error::Damaged)
    );
}

#[test]
fn animation_stops_at_a_damaged_frame() {
    assert_eq!(
        controls(
            &gif(
                1,
                1,
                &[
                    &picture([0, 0, 1, 1], 1),
                    &[
                        &[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2][..],
                        &blocks(&pack(&[4, 7]))
                    ]
                    .concat(),
                    &picture([0, 0, 1, 1], 2)
                ]
            ),
            None
        ),
        [
            "a=T,q=2,f=32,s=1,v=1,I=1,m=0",
            "a=a,q=2,I=1,r=1,z=100",
            "a=a,q=2,I=1,s=3,v=2",
        ]
    );
}

#[test]
fn jpeg_is_sent_as_rgba_pixels_at_its_own_size() {
    assert_eq!(
        controls(&flat_jpeg(16, 8), None),
        ["a=T,q=2,f=32,s=16,v=8,m=0"]
    );
}

#[test]
fn jpeg_pixels_are_decoded_for_the_terminal() {
    assert_eq!(
        payload(&flat_jpeg(16, 8), None),
        [144, 144, 144, 255].repeat(128)
    );
}

#[test]
fn jpeg_as_wide_as_the_window_keeps_its_size() {
    assert_eq!(
        controls(&flat_jpeg(80, 8), window(10, 80)),
        ["a=T,q=2,f=32,s=80,v=8,m=0"]
    );
}

#[test]
fn jpeg_wider_than_the_window_is_shrunk_to_it() {
    assert_eq!(
        controls(&flat_jpeg(160, 8), window(10, 80)),
        ["a=T,q=2,f=32,s=80,v=4,m=0"]
    );
}

#[test]
fn jpeg_wider_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(
        controls(&flat_jpeg(4104, 8), None)[0],
        "a=T,q=2,f=32,s=4096,v=7,m=1"
    );
}

#[test]
fn jpeg_taller_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(
        controls(&flat_jpeg(8, 4104), None)[0],
        "a=T,q=2,f=32,s=7,v=4096,m=1"
    );
}

#[test]
fn damaged_jpeg_is_rejected() {
    let data = flat_jpeg(16, 8);
    assert_eq!(render(&data[..data.len() - 2], None), Err(Error::Damaged));
}

#[test]
fn jpeg_wider_than_the_largest_size_is_rejected() {
    assert_eq!(render(&jpeg_header(16385, 8), None), Err(Error::Large));
}

#[test]
fn file_with_only_the_start_of_a_jpeg_is_in_an_unknown_format() {
    assert_eq!(render(&[0xFF, 0xD8], None), Err(Error::Format));
}

#[test]
fn webp_is_sent_as_rgba_pixels_at_its_own_size() {
    assert_eq!(controls(SQUARE, None), ["a=T,q=2,f=32,s=2,v=2,m=0"]);
}

#[test]
fn webp_pixels_are_sent_as_decoded() {
    assert_eq!(
        payload(SQUARE, None),
        [
            16, 32, 48, 255, 64, 80, 96, 255, 112, 128, 144, 255, 16, 32, 48, 255
        ]
    );
}

#[test]
fn webp_as_wide_as_the_window_keeps_its_size() {
    assert_eq!(controls(NINE, window(1, 9)), ["a=T,q=2,f=32,s=9,v=1,m=0"]);
}

#[test]
fn webp_wider_than_the_window_is_shrunk_to_its_width() {
    assert_eq!(controls(NINE, window(1, 8)), ["a=T,q=2,f=32,s=8,v=1,m=0"]);
}

#[test]
fn webp_wider_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(controls(WIDE, None)[0], "a=T,q=2,f=32,s=4096,v=1,m=1");
}

#[test]
fn webp_taller_than_the_terminal_limit_is_shrunk_to_the_limit() {
    assert_eq!(controls(TALL, None)[0], "a=T,q=2,f=32,s=1,v=4096,m=1");
}

#[test]
fn damaged_webp_is_rejected() {
    assert_eq!(render(&SQUARE[..30], None), Err(Error::Damaged));
}

#[test]
fn webp_wider_than_the_largest_size_is_rejected() {
    assert_eq!(render(&canvas(LARGEST + 1, 1), None), Err(Error::Large));
}

#[test]
fn webp_taller_than_the_largest_size_is_rejected() {
    assert_eq!(render(&canvas(1, LARGEST + 1), None), Err(Error::Large));
}

#[test]
fn animated_webp_is_sent_as_a_placement_its_frames_and_a_start() {
    assert_eq!(
        controls(&movie(0, &[(0, 70, NINE), (2, 30, NINE)]), None),
        [
            "a=T,q=2,f=32,s=9,v=3,I=1,m=0",
            "a=a,q=2,I=1,r=1,z=70",
            "a=f,q=2,f=32,s=9,v=3,I=1,X=1,z=30,m=0",
            "a=a,q=2,I=1,s=3,v=1",
        ]
    );
}

#[test]
fn animated_webp_frames_hold_the_whole_canvas() {
    let row = payload(NINE, None);
    assert_eq!(
        payloads(&movie(0, &[(0, 70, NINE), (2, 30, NINE)]), None),
        [
            [&row[..], &[0; 72]].concat(),
            Vec::new(),
            [&row[..], &[0; 36], &row].concat(),
            Vec::new(),
        ]
    );
}

#[test]
fn animated_webp_with_a_loop_count_of_one_plays_once() {
    assert_eq!(
        controls(&movie(1, &[(0, 70, NINE), (2, 30, NINE)]), None)
            .last()
            .map(String::as_str),
        Some("a=a,q=2,I=1,s=3,v=2")
    );
}

#[test]
fn animated_webp_with_a_loop_count_plays_that_many_times() {
    assert_eq!(
        controls(&movie(3, &[(0, 70, NINE), (2, 30, NINE)]), None)
            .last()
            .map(String::as_str),
        Some("a=a,q=2,I=1,s=3,v=4")
    );
}

#[test]
fn webp_with_one_animation_frame_is_sent_as_a_still() {
    assert_eq!(
        controls(&movie(0, &[(0, 70, NINE)]), None),
        ["a=T,q=2,f=32,s=9,v=3,m=0"]
    );
}

#[test]
fn animated_webp_whose_first_frame_is_damaged_is_rejected() {
    assert_eq!(
        render(&movie(0, &[(0, 70, &NINE[..30]), (2, 30, NINE)]), None),
        Err(Error::Damaged)
    );
}

#[test]
fn error_names_a_file_in_an_unknown_format() {
    assert_eq!(
        Error::Format.to_string(),
        "the file is not in an image format that icat reads"
    );
}

#[test]
fn error_names_the_largest_size() {
    assert_eq!(
        Error::Large.to_string(),
        "the image is larger than 16384 pixels on a side"
    );
}

#[test]
fn error_names_damaged_image_data() {
    assert_eq!(Error::Damaged.to_string(), "the image data is damaged");
}
