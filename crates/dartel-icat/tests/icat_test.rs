#![cfg(unix)]

use std::fs::File;
use std::process::Command;

use dartel_icat::{Error, LARGEST, Window, render};
use dartel_image::base64;
use dartel_pty::{Pty, Size};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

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

fn window(cols: u16, width: u16) -> Option<Window> {
    Window::new(cols, width)
}

fn commands(output: &[u8]) -> Vec<(String, Vec<u8>)> {
    String::from_utf8_lossy(output)
        .trim_matches(['\r', '\n'])
        .split_terminator("\x1b\\")
        .map(|command| {
            let (control, data) = command
                .strip_prefix("\x1b_G")
                .and_then(|command| command.split_once(';'))
                .unwrap();
            (control.to_owned(), data.as_bytes().to_vec())
        })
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
fn file_that_is_no_png_is_rejected() {
    assert_eq!(render(b"GIF89a", None), Err(Error::Format));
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
fn error_names_a_file_that_is_no_png() {
    assert_eq!(Error::Format.to_string(), "the file is not a PNG image");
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
