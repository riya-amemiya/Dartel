use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, process};

use dartel_term::{PLACEHOLDER, Term, Tile};
use dartel_vt::Parser;

const COLOR: [u8; 3] = [200, 100, 50];
const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const NO_FRAME: &str = "ENOENT:no frame with this number";
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x72, 0xB6, 0x0D,
    0x24, 0x00, 0x00, 0x00, 0x19, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x05, 0xC1, 0x01, 0x01, 0x00,
    0x00, 0x08, 0x80, 0x20, 0x7A, 0xD6, 0xB4, 0x9E, 0x1B, 0x88, 0xE4, 0x86, 0x94, 0x7D, 0x3D, 0x23,
    0x06, 0xBC, 0x93, 0xB0, 0x33, 0x6B, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42,
    0x60, 0x82,
];
const GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x03, 0x00, 0x02, 0x00, 0xF0, 0x00, 0x00, 0x00, 0xFF, 0x00,
    0x00, 0x00, 0x00, 0x21, 0xF9, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0xFF, 0x0B, 0x49, 0x6D,
    0x61, 0x67, 0x65, 0x4D, 0x61, 0x67, 0x69, 0x63, 0x6B, 0x0E, 0x67, 0x61, 0x6D, 0x6D, 0x61, 0x3D,
    0x30, 0x2E, 0x34, 0x35, 0x34, 0x35, 0x34, 0x35, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00,
    0x02, 0x00, 0x00, 0x02, 0x02, 0x84, 0x5F, 0x00, 0x3B,
];
const ANIMATED_GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x02, 0x00, 0x02, 0x00, 0xF0, 0x00, 0x00, 0xFF, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x21, 0xFF, 0x0B, 0x4E, 0x45, 0x54, 0x53, 0x43, 0x41, 0x50, 0x45, 0x32, 0x2E,
    0x30, 0x03, 0x01, 0x00, 0x00, 0x00, 0x21, 0xF9, 0x04, 0x00, 0x0A, 0x00, 0x00, 0x00, 0x21, 0xFF,
    0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67, 0x69, 0x63, 0x6B, 0x0E, 0x67, 0x61, 0x6D,
    0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35, 0x34, 0x35, 0x00, 0x2C, 0x00, 0x00, 0x00,
    0x00, 0x02, 0x00, 0x02, 0x00, 0x00, 0x02, 0x02, 0x84, 0x51, 0x00, 0x21, 0xF9, 0x04, 0x00, 0x0A,
    0x00, 0x00, 0x00, 0x21, 0xFF, 0x0B, 0x49, 0x6D, 0x61, 0x67, 0x65, 0x4D, 0x61, 0x67, 0x69, 0x63,
    0x6B, 0x0E, 0x67, 0x61, 0x6D, 0x6D, 0x61, 0x3D, 0x30, 0x2E, 0x34, 0x35, 0x34, 0x35, 0x34, 0x35,
    0x00, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x02, 0x00, 0x80, 0x00, 0x00, 0xFF, 0x00, 0x00,
    0x00, 0x02, 0x02, 0x84, 0x51, 0x00, 0x3B,
];
const JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x02, 0x01, 0x01, 0x01, 0x01, 0x01, 0x02,
    0x01, 0x01, 0x01, 0x02, 0x02, 0x02, 0x02, 0x02, 0x04, 0x03, 0x02, 0x02, 0x02, 0x02, 0x05, 0x04,
    0x04, 0x03, 0x04, 0x06, 0x05, 0x06, 0x06, 0x06, 0x05, 0x06, 0x06, 0x06, 0x07, 0x09, 0x08, 0x06,
    0x07, 0x09, 0x07, 0x06, 0x06, 0x08, 0x0B, 0x08, 0x09, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A, 0x06, 0x08,
    0x0B, 0x0C, 0x0B, 0x0A, 0x0C, 0x09, 0x0A, 0x0A, 0x0A, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x02,
    0x00, 0x03, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xC4, 0x00, 0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xC4, 0x00, 0x14,
    0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x3F, 0xFF, 0xD9,
];
const WEBP: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x1C, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x4C,
    0x0F, 0x00, 0x00, 0x00, 0x2F, 0x02, 0x40, 0x00, 0x00, 0x07, 0x10, 0xD1, 0xFF, 0xFE, 0x07, 0x22,
    0xA2, 0xFF, 0x01, 0x00,
];
const ANIMATED_WEBP: &[u8] = &[
    0x52, 0x49, 0x46, 0x46, 0x84, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x58,
    0x0A, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x41, 0x4E,
    0x49, 0x4D, 0x06, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x41, 0x4E, 0x4D, 0x46,
    0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x64, 0x00, 0x00, 0x02, 0x56, 0x50, 0x38, 0x4C, 0x0F, 0x00, 0x00, 0x00, 0x2F, 0x01, 0x40, 0x00,
    0x00, 0x07, 0x10, 0xFD, 0x8F, 0xFE, 0x07, 0x22, 0xA2, 0xFF, 0x01, 0x00, 0x41, 0x4E, 0x4D, 0x46,
    0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x64, 0x00, 0x00, 0x00, 0x56, 0x50, 0x38, 0x4C, 0x0F, 0x00, 0x00, 0x00, 0x2F, 0x01, 0x40, 0x00,
    0x00, 0x07, 0x10, 0xD1, 0xFF, 0xFE, 0x07, 0x22, 0xA2, 0xFF, 0x01, 0x00,
];
const PNG_PIXELS: [u8; 16] = [255, 0, 0, 255, 0, 128, 0, 128, 0, 0, 0, 0, 64, 64, 64, 64];
const MISSING: &str = "ENOENT:no image with this id";
const UNREADABLE: &str = "EBADF:Failed to read image file";
const NO_PARENT: &str = "ENOPARENT:no placement with these parent ids";
const DIGITS: [char; 3] = ['\u{305}', '\u{30D}', '\u{30E}'];

fn term(lines: usize, cols: usize) -> Term {
    let mut term = Term::new(lines, cols, 100);
    term.set_cell_size(10, 20);
    term
}

fn feed(term: &mut Term, input: &[u8]) {
    Parser::new().advance(term, input);
}

fn fed(lines: usize, cols: usize, inputs: &[&[u8]]) -> Term {
    let mut term = term(lines, cols);
    for input in inputs {
        feed(&mut term, input);
    }
    term
}

fn reply(term: &mut Term) -> String {
    String::from_utf8(term.take_reply()).unwrap()
}

fn answered(inputs: &[&[u8]]) -> String {
    reply(&mut fed(6, 8, inputs))
}

fn answer(id: u32, message: &str) -> String {
    format!("\x1b_Gi={id};{message}\x1b\\")
}

fn cursor(term: &Term) -> (usize, usize) {
    (term.cursor().line, term.cursor().column)
}

fn encoded(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let value = chunk
                .iter()
                .fold(0_u32, |value, &byte| value << 8 | u32::from(byte))
                << (8 * (3 - chunk.len()));
            (0..4).map(move |index| {
                if index <= chunk.len() {
                    char::from(ALPHABET[(value >> (18 - 6 * index) & 63) as usize])
                } else {
                    '='
                }
            })
        })
        .collect()
}

fn deflated(data: &[u8]) -> Vec<u8> {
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

fn kitty(control: &str, data: &[u8]) -> Vec<u8> {
    format!("\x1b_G{control};{}\x1b\\", encoded(data)).into_bytes()
}

fn named(control: &str, path: &Path) -> Vec<u8> {
    kitty(control, path.as_os_str().as_bytes())
}

fn scratch(test: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let directory = env::temp_dir().join(format!("dartel-graphics-{}-{test}", process::id()));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn solid(control: &str, width: usize, height: usize) -> Vec<u8> {
    kitty(
        &format!("f=24,s={width},v={height},{control}"),
        &COLOR.repeat(width * height),
    )
}

fn checkered(control: &str) -> Vec<u8> {
    let pixels: Vec<u8> = (0..4_u8)
        .flat_map(|y| (0..4).flat_map(move |x| [x * 10, y * 10, 0]))
        .collect();
    kitty(&format!("f=24,s=4,v=4,{control}"), &pixels)
}

fn sixel(data: &str) -> Vec<u8> {
    format!("\x1bPq{data}\x1b\\").into_bytes()
}

fn tiles(term: &Term, line: usize) -> &[Tile] {
    term.grid().row(line).tiles()
}

fn shape(tile: &Tile) -> (u16, u32, u32, u32) {
    (tile.column, tile.y, tile.width, tile.height)
}

fn layout(term: &Term) -> Vec<Vec<(u16, u32, u32, u32)>> {
    (0..term.lines())
        .map(|line| tiles(term, line).iter().map(shape).collect())
        .collect()
}

fn cuts(term: &Term, line: usize) -> Vec<(u16, u32, u32)> {
    tiles(term, line)
        .iter()
        .map(|tile| (tile.column, tile.x, tile.width))
        .collect()
}

fn counts(term: &Term) -> Vec<usize> {
    (0..term.lines())
        .map(|line| tiles(term, line).len())
        .collect()
}

fn size(term: &Term) -> (u32, u32) {
    let picture = &tiles(term, 0)[0].picture;
    (picture.width, picture.height)
}

fn pair() -> Term {
    let mut term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1", 10, 20),
            b"\x1b[3;4H",
            &solid("a=T,i=2", 10, 20),
        ],
    );
    term.take_reply();
    term
}

fn deleted(control: &str) -> Vec<usize> {
    let mut term = pair();
    feed(&mut term, &kitty(control, &[]));
    counts(&term)
}

fn kept(term: &mut Term, id: u32) -> bool {
    feed(term, &kitty(&format!("a=p,i={id},C=1"), &[]));
    reply(term) == answer(id, "OK")
}

fn pixel(control: &str, rgba: [u8; 4]) -> Vec<u8> {
    kitty(&format!("s=1,v=1,{control}"), &rgba)
}

fn order(control: &str) -> Vec<u8> {
    kitty(control, &[])
}

fn animation() -> Term {
    fed(
        6,
        8,
        &[
            &pixel("a=T,i=1,q=1", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            &pixel("a=f,i=1,q=1", BLUE),
            &order("a=a,i=1,r=1,z=100,q=1"),
        ],
    )
}

fn wide(inputs: &[&[u8]]) -> Term {
    let mut term = fed(6, 8, &[&kitty("a=T,i=1,s=2,v=1,q=1", &[RED, RED].concat())]);
    for input in inputs {
        feed(&mut term, input);
    }
    term
}

fn shown(term: &Term) -> Vec<u8> {
    tiles(term, 0)[0].picture.pixels.clone()
}

fn run(term: &mut Term, start: Instant, times: &[u64]) -> Option<Instant> {
    times.iter().fold(None, |_, &time| {
        term.animate(start + Duration::from_millis(time))
    })
}

fn played(controls: &[&str], times: &[u64]) -> Vec<u8> {
    let mut term = animation();
    for control in controls {
        feed(&mut term, &order(control));
    }
    run(&mut term, Instant::now(), times);
    shown(&term)
}

fn placeholder(numbers: &[usize]) -> String {
    std::iter::once(PLACEHOLDER)
        .chain(numbers.iter().map(|&number| DIGITS[number]))
        .collect()
}

fn hollow(control: &str, text: &str) -> Term {
    fed(
        6,
        8,
        &[
            &solid(&format!("a=T,U=1,q=2,{control}"), 10, 10),
            text.as_bytes(),
        ],
    )
}

fn seated(term: &Term, line: usize) -> Vec<(u16, u32, u32)> {
    term.placeholder_tiles(line)
        .iter()
        .map(|tile| (tile.column, tile.x, tile.y))
        .collect()
}

fn erased(control: &str) -> bool {
    let mut term = hollow("i=1,c=2,r=2", "");
    feed(&mut term, &order(control));
    term.has_virtual_placements()
}

fn family(inputs: &[&str]) -> Term {
    let mut term = fed(
        6,
        8,
        &[
            &solid("a=t,i=1,q=2", 10, 20),
            &solid("a=t,i=2,q=2", 10, 20),
            &solid("a=t,i=3,q=2", 30, 40),
            b"\x1b[3;4H",
            &order("a=p,i=1,p=1,q=2"),
        ],
    );
    for input in inputs {
        feed(&mut term, &order(input));
    }
    term
}

fn relatives(term: &Term) -> Vec<(usize, u16)> {
    term.relative_tiles()
        .iter()
        .map(|(line, tile)| (*line, tile.column))
        .collect()
}

fn chained(count: u32) -> String {
    let mut term = family(&["a=p,i=2,p=1,P=1,q=1"]);
    for placement in 2..=count {
        feed(
            &mut term,
            &order(&format!(
                "a=p,i=2,p={placement},P=2,Q={},q=1",
                placement - 1
            )),
        );
    }
    reply(&mut term)
}

fn jumped(term: &mut Term, frame: u32) -> Vec<u8> {
    feed(term, &order(&format!("a=a,i=1,c={frame},q=1")));
    term.animate(Instant::now());
    shown(term)
}

#[test]
fn displayed_image_is_cut_into_one_tile_per_row() {
    let term = fed(6, 8, &[&solid("a=T", 30, 50)]);
    assert_eq!(
        layout(&term),
        [
            vec![(0, 0, 30, 20)],
            vec![(0, 20, 30, 20)],
            vec![(0, 40, 30, 10)],
            vec![],
            vec![],
            vec![]
        ]
    );
}

#[test]
fn cursor_ends_on_the_last_image_row_past_its_last_column() {
    let term = fed(6, 8, &[&solid("a=T", 30, 50)]);
    assert_eq!(cursor(&term), (2, 3));
}

#[test]
fn cursor_policy_one_leaves_the_cursor_in_place() {
    let term = fed(6, 8, &[&solid("a=T,C=1", 30, 50)]);
    assert_eq!(cursor(&term), (0, 0));
}

#[test]
fn image_starts_at_the_cursor_cell() {
    let term = fed(6, 8, &[b"\x1b[2;3H", &solid("a=T", 10, 20)]);
    assert_eq!(layout(&term)[1], [(2, 0, 10, 20)]);
}

#[test]
fn image_reaching_the_right_edge_moves_the_cursor_to_the_next_line() {
    let term = fed(6, 3, &[&solid("a=T", 30, 20)]);
    assert_eq!(cursor(&term), (1, 0));
}

#[test]
fn image_wider_than_the_remaining_columns_is_cut_off() {
    let term = fed(6, 2, &[&solid("a=T", 30, 20)]);
    assert_eq!(layout(&term)[0], [(0, 0, 20, 20)]);
}

#[test]
fn image_taller_than_the_screen_scrolls_it() {
    let term = fed(2, 8, &[&solid("a=T", 10, 60)]);
    assert_eq!(
        (
            term.grid().absolute(0).tiles().iter().map(shape).collect(),
            layout(&term)
        ),
        (
            vec![(0, 0, 10, 20)],
            vec![vec![(0, 20, 10, 20)], vec![(0, 40, 10, 20)]]
        )
    );
}

#[test]
fn cursor_policy_one_clips_the_image_at_the_bottom() {
    let term = fed(2, 8, &[&solid("a=T,C=1", 10, 60)]);
    assert_eq!(
        (term.grid().history(), layout(&term)),
        (0, vec![vec![(0, 0, 10, 20)], vec![(0, 20, 10, 20)]])
    );
}

#[test]
fn image_below_the_scroll_region_stops_at_the_last_row() {
    let term = fed(6, 8, &[b"\x1b[1;2r\x1b[6;1H", &solid("a=T", 10, 60)]);
    assert_eq!(counts(&term), [0, 0, 0, 0, 0, 1]);
}

#[test]
fn image_id_is_acknowledged() {
    assert_eq!(answered(&[&solid("a=t,i=7", 1, 1)]), answer(7, "OK"));
}

#[test]
fn command_without_an_id_is_not_answered() {
    assert_eq!(answered(&[&solid("a=t", 1, 1)]), "");
}

#[test]
fn quiet_level_one_drops_the_acknowledgement() {
    assert_eq!(answered(&[&solid("a=t,i=7,q=1", 1, 1)]), "");
}

#[test]
fn quiet_level_one_keeps_errors() {
    assert_eq!(answered(&[&kitty("a=p,i=7,q=1", &[])]), answer(7, MISSING));
}

#[test]
fn quiet_level_two_drops_errors() {
    assert_eq!(answered(&[&kitty("a=p,i=7,q=2", &[])]), "");
}

#[test]
fn image_number_is_answered_with_a_new_id() {
    assert_eq!(
        answered(&[&solid("a=t,I=13", 1, 1)]),
        "\x1b_Gi=4294967295,I=13;OK\x1b\\"
    );
}

#[test]
fn id_together_with_a_number_is_rejected() {
    assert_eq!(
        answered(&[&solid("a=t,i=1,I=2", 1, 1)]),
        "\x1b_Gi=1,I=2;EINVAL:an image id and an image number were both given\x1b\\"
    );
}

#[test]
fn placement_id_is_echoed_when_an_image_is_displayed() {
    assert_eq!(
        answered(&[&solid("a=T,i=7,p=3", 1, 1)]),
        "\x1b_Gi=7,p=3;OK\x1b\\"
    );
}

#[test]
fn placement_id_is_left_out_when_an_image_is_only_stored() {
    assert_eq!(answered(&[&solid("a=t,i=7,p=3", 1, 1)]), answer(7, "OK"));
}

#[test]
fn query_checks_the_data_without_keeping_the_image() {
    assert_eq!(
        answered(&[&solid("a=q,i=31", 1, 1), &kitty("a=p,i=31", &[])]),
        answer(31, "OK") + &answer(31, MISSING)
    );
}

#[test]
fn stored_image_is_not_displayed() {
    let term = fed(6, 8, &[&solid("a=t,i=5", 10, 20)]);
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn stored_image_is_displayed_by_a_later_put() {
    let term = fed(6, 8, &[&solid("a=t,i=5", 10, 20), &kitty("a=p,i=5", &[])]);
    assert_eq!(layout(&term)[0], [(0, 0, 10, 20)]);
}

#[test]
fn put_by_number_shows_the_newest_image_with_that_number() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=t,I=4", 10, 20),
            &solid("a=t,I=4", 20, 20),
            &kitty("a=p,I=4", &[]),
        ],
    );
    assert_eq!(layout(&term)[0], [(0, 0, 20, 20)]);
}

#[test]
fn put_by_an_unknown_number_reports_a_missing_image() {
    assert_eq!(
        answered(&[&kitty("a=p,I=5", &[])]),
        format!("\x1b_Gi=0,I=5;{MISSING}\x1b\\")
    );
}

#[test]
fn command_without_a_payload_separator_is_understood() {
    assert_eq!(answered(&[b"\x1b_Ga=p,i=3\x1b\\"]), answer(3, MISSING));
}

#[test]
fn control_entries_without_a_value_are_skipped() {
    assert_eq!(answered(&[b"\x1b_Ga=p,junk,i=3\x1b\\"]), answer(3, MISSING));
}

#[test]
fn control_values_that_are_not_numbers_count_as_zero() {
    assert_eq!(
        answered(&[b"\x1b_Ga=p,i=3,q=loud\x1b\\"]),
        answer(3, MISSING)
    );
}

#[test]
fn unknown_control_keys_are_skipped() {
    assert_eq!(answered(&[b"\x1b_Ga=p,i=3,J=1\x1b\\"]), answer(3, MISSING));
}

#[test]
fn application_strings_for_other_programs_are_ignored() {
    assert_eq!(answered(&[b"\x1b_Xa=p,i=3\x1b\\"]), "");
}

#[test]
fn chunked_data_is_joined_before_decoding() {
    let data = encoded(&COLOR.repeat(3));
    let term = fed(
        6,
        8,
        &[format!(
            "\x1b_Ga=T,f=24,s=3,v=1,m=1;{}\x1b\\\x1b_Gm=1;{}\x1b\\\x1b_Gm=0;{}\x1b\\",
            &data[..4],
            &data[4..8],
            &data[8..]
        )
        .as_bytes()],
    );
    assert_eq!(layout(&term)[0], [(0, 0, 3, 1)]);
}

#[test]
fn quiet_level_of_a_later_chunk_applies_to_the_whole_transfer() {
    let data = encoded(&COLOR.repeat(2));
    assert_eq!(
        answered(&[format!(
            "\x1b_Ga=t,f=24,s=2,v=1,i=9,m=1;{}\x1b\\\x1b_Gm=0,q=1;{}\x1b\\",
            &data[..4],
            &data[4..]
        )
        .as_bytes()]),
        ""
    );
}

#[test]
fn delete_command_abandons_a_chunked_transfer() {
    let data = encoded(&COLOR.repeat(2));
    assert_eq!(
        answered(&[format!(
            "\x1b_Ga=t,f=24,s=2,v=1,i=9,m=1;{}\x1b\\\x1b_Ga=d\x1b\\\x1b_Gm=0;{}\x1b\\\x1b_Ga=p,i=9\x1b\\",
            &data[..4],
            &data[4..]
        )
        .as_bytes()]),
        answer(9, MISSING)
    );
}

#[test]
fn chunks_padded_on_their_own_are_joined() {
    let pixels = COLOR.repeat(3);
    let term = fed(
        6,
        8,
        &[format!(
            "\x1b_Ga=T,f=24,s=3,v=1,m=1\x1b\\\x1b_Gm=1;{}\x1b\\\x1b_Gm=1;{}\x1b\\\x1b_Gm=0\x1b\\",
            encoded(&pixels[..4]),
            encoded(&pixels[4..])
        )
        .as_bytes()],
    );
    assert_eq!(layout(&term)[0], [(0, 0, 3, 1)]);
}

#[test]
fn first_chunk_outside_base64_fails_the_whole_transfer() {
    assert_eq!(
        answered(&[format!(
            "\x1b_Ga=t,f=24,s=1,v=1,i=9,m=1;!!!!\x1b\\\x1b_Gm=0;{}\x1b\\",
            encoded(&COLOR)
        )
        .as_bytes()]),
        answer(9, "EINVAL:the payload is not base64")
    );
}

#[test]
fn later_chunk_outside_base64_fails_the_whole_transfer() {
    assert_eq!(
        answered(&[format!(
            "\x1b_Ga=t,f=24,s=1,v=1,i=9,m=1;{}\x1b\\\x1b_Gm=0;!!!!\x1b\\",
            encoded(&COLOR)
        )
        .as_bytes()]),
        answer(9, "EINVAL:the payload is not base64")
    );
}

#[test]
fn compressed_pixels_are_inflated() {
    let term = fed(6, 8, &[&kitty("a=T,f=24,s=1,v=1,o=z", &deflated(&COLOR))]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, [200, 100, 50, 255]);
}

#[test]
fn png_data_carries_its_own_size() {
    let term = fed(6, 8, &[&kitty("a=T,f=100", PNG)]);
    assert_eq!(size(&term), (2, 2));
}

#[test]
fn translucent_pixels_are_stored_premultiplied() {
    let term = fed(6, 8, &[&kitty("a=T,f=100", PNG)]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, PNG_PIXELS);
}

#[test]
fn compressed_png_data_is_inflated_first() {
    let term = fed(6, 8, &[&kitty("a=T,f=100,o=z", &deflated(PNG))]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, PNG_PIXELS);
}

#[test]
fn rgba_pixels_are_accepted_by_default() {
    let term = fed(6, 8, &[&kitty("a=T,s=1,v=1", &[255, 0, 0, 128])]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, [128, 0, 0, 128]);
}

#[test]
fn unsupported_pixel_format_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=8,s=1,v=1", &[0])]),
        answer(1, "EINVAL:unsupported image format")
    );
}

#[test]
fn raw_pixels_without_a_size_are_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=24", &COLOR)]),
        answer(1, "EINVAL:the image size is missing or too large")
    );
}

#[test]
fn raw_pixels_wider_than_the_limit_are_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,s=4097,v=1", &[0; 4])]),
        answer(1, "EINVAL:the image size is missing or too large")
    );
}

#[test]
fn raw_pixels_taller_than_the_limit_are_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,s=1,v=4097", &[0; 4])]),
        answer(1, "EINVAL:the image size is missing or too large")
    );
}

#[test]
fn image_is_read_from_a_file() {
    let path = scratch("file", "image.png", PNG);
    let term = fed(6, 8, &[&named("a=T,f=100,t=f", &path)]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, PNG_PIXELS);
}

#[test]
fn file_is_kept_after_the_read() {
    let path = scratch("kept", "tty-graphics-protocol.png", PNG);
    fed(6, 8, &[&named("a=T,f=100,t=f", &path)]);
    assert!(path.exists());
}

#[test]
fn file_transfer_is_acknowledged() {
    let path = scratch("acknowledged", "image.png", PNG);
    assert_eq!(
        answered(&[&named("a=t,i=1,f=100,t=f", &path)]),
        answer(1, "OK")
    );
}

#[test]
fn size_and_offset_read_a_part_of_the_file() {
    let path = scratch("part", "pixels", &[9, 9, 9, 255, 0, 0, 128, 9]);
    let term = fed(6, 8, &[&named("a=T,s=1,v=1,t=f,S=4,O=3", &path)]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, [128, 0, 0, 128]);
}

#[test]
fn size_past_the_end_of_the_file_is_rejected() {
    let path = scratch("short", "pixels", &[255, 0, 0]);
    assert_eq!(
        answered(&[&named("a=t,i=1,s=1,v=1,t=f,S=4", &path)]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn offset_past_the_end_of_the_file_is_rejected() {
    let path = scratch("offset", "pixels", &[255, 0, 0, 255]);
    assert_eq!(
        answered(&[&named("a=t,i=1,s=1,v=1,t=f,O=5", &path)]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn missing_file_is_rejected() {
    let path = scratch("missing", "image.png", PNG).with_file_name("absent.png");
    assert_eq!(
        answered(&[&named("a=t,i=1,f=100,t=f", &path)]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn relative_path_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=100,t=f", b"Cargo.toml")]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn directory_is_rejected() {
    let path = scratch("directory", "image.png", PNG);
    assert_eq!(
        answered(&[&named("a=t,i=1,f=100,t=f", path.parent().unwrap())]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn device_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=100,t=f", b"/dev/zero")]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn file_that_is_not_an_image_is_rejected_like_a_missing_file() {
    let path = scratch("garbage", "image.png", b"not a picture");
    assert_eq!(
        answered(&[&named("a=t,i=1,f=100,t=f", &path)]),
        answer(1, UNREADABLE)
    );
}

#[test]
fn file_behind_a_symbolic_link_is_read() {
    let path = scratch("link", "image.png", PNG);
    let link = path.with_file_name("link.png");
    symlink(&path, &link).unwrap();
    let term = fed(6, 8, &[&named("a=T,f=100,t=f", &link)]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, PNG_PIXELS);
}

#[test]
fn temporary_file_is_deleted_after_the_read() {
    let path = scratch("temporary", "tty-graphics-protocol.png", PNG);
    fed(6, 8, &[&named("a=T,f=100,t=t", &path)]);
    assert!(!path.exists());
}

#[test]
fn temporary_file_is_shown() {
    let path = scratch("shown", "tty-graphics-protocol.png", PNG);
    let term = fed(6, 8, &[&named("a=T,f=100,t=t", &path)]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, PNG_PIXELS);
}

#[test]
fn replayed_output_leaves_the_temporary_file_alone() {
    let path = scratch("replayed", "tty-graphics-protocol.png", PNG);
    let mut replay = Term::new(6, 8, 0).replay(&Parser::new(), false);
    replay.advance(&named("a=T,f=100,t=t", &path), &mut Vec::new());
    assert!(path.exists());
}

#[test]
fn temporary_file_without_the_protocol_name_is_kept() {
    let path = scratch("unnamed", "image.png", PNG);
    fed(6, 8, &[&named("a=T,f=100,t=t", &path)]);
    assert!(path.exists());
}

#[test]
fn temporary_file_outside_the_temporary_directories_is_kept() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "dartel-graphics-{}-tty-graphics-protocol.png",
        process::id()
    ));
    fs::write(&path, PNG).unwrap();
    fed(6, 8, &[&named("a=T,f=100,t=t", &path)]);
    assert!(path.exists());
}

#[test]
fn temporary_file_named_through_a_link_keeps_its_target() {
    let path = scratch("target", "image.png", PNG);
    let link = path.with_file_name("tty-graphics-protocol.png");
    symlink(&path, &link).unwrap();
    fed(6, 8, &[&named("a=T,f=100,t=t", &link)]);
    assert!(path.exists());
}

#[test]
fn shared_memory_transmission_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,t=s,f=100", b"/image")]),
        answer(1, "EINVAL:shared memory transmission is not supported")
    );
}

#[test]
fn unknown_transmission_medium_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,t=x,f=100", PNG)]),
        answer(1, "EINVAL:unknown transmission medium")
    );
}

#[test]
fn payload_outside_base64_is_rejected() {
    assert_eq!(
        answered(&[b"\x1b_Ga=t,i=1,f=24,s=1,v=1;!!!!\x1b\\"]),
        answer(1, "EINVAL:the payload is not base64")
    );
}

#[test]
fn payload_that_does_not_inflate_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=24,s=1,v=1,o=z", &COLOR)]),
        answer(1, "EINVAL:the payload is not zlib data")
    );
}

#[test]
fn rgb_pixels_that_do_not_fill_the_image_are_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=24,s=2,v=2", &COLOR)]),
        answer(1, "EINVAL:the image data is malformed")
    );
}

#[test]
fn rgba_pixels_that_do_not_fill_the_image_are_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=32,s=2,v=2", &[0; 4])]),
        answer(1, "EINVAL:the image data is malformed")
    );
}

#[test]
fn broken_png_data_is_rejected() {
    assert_eq!(
        answered(&[&kitty("a=t,i=1,f=100", &PNG[..40])]),
        answer(1, "EINVAL:the image data is malformed")
    );
}

#[test]
fn frame_is_acknowledged() {
    assert_eq!(
        answered(&[&pixel("a=t,i=1,q=1", RED), &pixel("a=f,i=1", GREEN)]),
        answer(1, "OK")
    );
}

#[test]
fn frame_for_an_unknown_image_is_reported_missing() {
    assert_eq!(answered(&[&pixel("a=f,i=1", GREEN)]), answer(1, MISSING));
}

#[test]
fn frame_by_number_goes_to_the_newest_image_with_that_number() {
    assert_eq!(
        answered(&[&pixel("a=t,I=4,q=1", RED), &pixel("a=f,I=4", GREEN)]),
        "\x1b_Gi=4294967295,I=4;OK\x1b\\"
    );
}

#[test]
fn frame_data_outside_the_image_is_rejected() {
    let mut term = wide(&[&pixel("a=f,i=1,x=2", GREEN)]);
    assert_eq!(
        reply(&mut term),
        answer(1, "EINVAL:the frame data is outside the image")
    );
}

#[test]
fn frame_with_a_base_past_the_last_frame_is_rejected() {
    let mut term = wide(&[&pixel("a=f,i=1,c=3", GREEN)]);
    assert_eq!(reply(&mut term), answer(1, NO_FRAME));
}

#[test]
fn frame_with_an_edit_past_the_last_frame_is_rejected() {
    let mut term = wide(&[&pixel("a=f,i=1,r=2", GREEN)]);
    assert_eq!(reply(&mut term), answer(1, NO_FRAME));
}

#[test]
fn new_frame_starts_from_a_transparent_canvas() {
    let mut term = wide(&[&pixel("a=f,i=1,x=1,q=1", GREEN)]);
    assert_eq!(jumped(&mut term, 2), [[0; 4], GREEN].concat());
}

#[test]
fn background_color_fills_the_canvas_of_a_new_frame() {
    let mut term = wide(&[&pixel("a=f,i=1,x=1,Y=65535,q=1", GREEN)]);
    assert_eq!(jumped(&mut term, 2), [BLUE, GREEN].concat());
}

#[test]
fn base_frame_fills_the_canvas_of_a_new_frame() {
    let mut term = wide(&[&pixel("a=f,i=1,x=1,c=1,q=1", GREEN)]);
    assert_eq!(jumped(&mut term, 2), [RED, GREEN].concat());
}

#[test]
fn frame_data_is_alpha_blended_onto_the_canvas() {
    let mut term = wide(&[&pixel("a=f,i=1,c=1,q=1", [0, 0, 255, 128])]);
    assert_eq!(jumped(&mut term, 2), [[127, 0, 128, 255], RED].concat());
}

#[test]
fn overwrite_mode_replaces_the_canvas_pixels() {
    let mut term = wide(&[&pixel("a=f,i=1,c=1,X=1,q=1", [0, 0, 255, 128])]);
    assert_eq!(jumped(&mut term, 2), [[0, 0, 128, 128], RED].concat());
}

#[test]
fn edited_root_frame_updates_its_placement() {
    let mut term = wide(&[&pixel("a=f,i=1,r=1,x=1,q=1", GREEN)]);
    term.animate(Instant::now());
    assert_eq!(shown(&term), [RED, GREEN].concat());
}

#[test]
fn edited_frame_keeps_its_other_pixels() {
    let mut term = wide(&[
        &pixel("a=f,i=1,c=1,q=1", GREEN),
        &pixel("a=f,i=1,r=2,x=1,q=1", BLUE),
    ]);
    assert_eq!(jumped(&mut term, 2), [GREEN, BLUE].concat());
}

#[test]
fn chunked_frame_data_is_joined() {
    let data = encoded(&GREEN);
    let mut term = fed(
        6,
        8,
        &[
            &pixel("a=T,i=1,q=1", RED),
            format!(
                "\x1b_Ga=f,i=1,s=1,v=1,q=1,m=1;{}\x1b\\\x1b_Ga=f,m=0;{}\x1b\\",
                &data[..4],
                &data[4..]
            )
            .as_bytes(),
        ],
    );
    assert_eq!(jumped(&mut term, 2), GREEN);
}

#[test]
fn current_frame_is_chosen_by_the_client() {
    assert_eq!(jumped(&mut animation(), 3), BLUE);
}

#[test]
fn current_frame_past_the_last_frame_is_rejected() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,c=4"));
    assert_eq!(reply(&mut term), answer(1, NO_FRAME));
}

#[test]
fn control_of_an_unknown_image_is_reported_missing() {
    assert_eq!(answered(&[&order("a=a,i=1,s=3")]), answer(1, MISSING));
}

#[test]
fn control_that_succeeds_gets_no_reply() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=3"));
    assert_eq!(reply(&mut term), "");
}

#[test]
fn placement_shows_the_current_frame() {
    let term = fed(
        6,
        8,
        &[
            &pixel("a=t,i=1,q=1", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            &order("a=a,i=1,c=2,q=1"),
            &order("a=p,i=1,q=1"),
        ],
    );
    assert_eq!(shown(&term), GREEN);
}

#[test]
fn new_animation_is_stopped() {
    assert_eq!(played(&[], &[0, 1000]), RED);
}

#[test]
fn running_animation_keeps_a_frame_until_its_gap_has_passed() {
    assert_eq!(played(&["a=a,i=1,s=3"], &[0, 99]), RED);
}

#[test]
fn running_animation_moves_on_once_the_gap_has_passed() {
    assert_eq!(played(&["a=a,i=1,s=3"], &[0, 100]), GREEN);
}

#[test]
fn running_animation_reports_when_the_frame_changes_next() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=3"));
    let start = Instant::now();
    assert_eq!(
        run(&mut term, start, &[0]),
        Some(start + Duration::from_millis(100))
    );
}

#[test]
fn new_frames_have_a_gap_of_forty_milliseconds() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=3"));
    let start = Instant::now();
    assert_eq!(
        run(&mut term, start, &[0, 100]),
        Some(start + Duration::from_millis(140))
    );
}

#[test]
fn frame_gap_is_taken_from_the_frame_data() {
    let mut term = fed(
        6,
        8,
        &[
            &pixel("a=T,i=1,q=1", RED),
            &pixel("a=f,i=1,z=250,q=1", GREEN),
            &order("a=a,i=1,s=3"),
        ],
    );
    let start = Instant::now();
    assert_eq!(
        run(&mut term, start, &[0]),
        Some(start + Duration::from_millis(250))
    );
}

#[test]
fn frame_gap_is_changed_by_a_control_command() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,r=2,z=500,s=3"));
    let start = Instant::now();
    assert_eq!(
        run(&mut term, start, &[0, 100]),
        Some(start + Duration::from_millis(600))
    );
}

#[test]
fn root_frame_without_a_gap_is_skipped() {
    let mut term = fed(
        6,
        8,
        &[
            &pixel("a=T,i=1,q=1", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            &order("a=a,i=1,s=3"),
        ],
    );
    term.animate(Instant::now());
    assert_eq!(shown(&term), GREEN);
}

#[test]
fn gapless_frame_is_skipped() {
    assert_eq!(played(&["a=a,i=1,r=2,z=-1,s=3"], &[0, 100]), BLUE);
}

#[test]
fn running_animation_loops_back_to_the_first_frame() {
    assert_eq!(played(&["a=a,i=1,s=3"], &[0, 100, 140, 180]), RED);
}

#[test]
fn loop_count_of_two_plays_the_frames_once() {
    assert_eq!(
        played(&["a=a,i=1,s=3,v=2"], &[0, 100, 140, 180, 1000]),
        BLUE
    );
}

#[test]
fn loop_count_of_three_plays_the_frames_twice() {
    assert_eq!(
        played(
            &["a=a,i=1,s=3,v=3"],
            &[0, 100, 140, 180, 280, 320, 360, 1000]
        ),
        BLUE
    );
}

#[test]
fn finished_animation_reports_no_next_change() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=3,v=2"));
    assert_eq!(run(&mut term, Instant::now(), &[0, 100, 140, 180]), None);
}

#[test]
fn stopping_resets_the_loop_counter() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=3,v=3"));
    let start = Instant::now();
    run(&mut term, start, &[0, 100, 140, 180]);
    feed(&mut term, &order("a=a,i=1,s=1"));
    feed(&mut term, &order("a=a,i=1,s=3"));
    run(&mut term, start, &[200, 300, 340, 380]);
    assert_eq!(shown(&term), RED);
}

#[test]
fn stopped_animation_keeps_its_frame() {
    assert_eq!(played(&["a=a,i=1,s=3", "a=a,i=1,s=1"], &[0, 1000]), RED);
}

#[test]
fn stopped_animation_reports_no_next_change() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=1"));
    assert_eq!(term.animate(Instant::now()), None);
}

#[test]
fn loading_animation_waits_at_the_last_frame() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=2"));
    let start = Instant::now();
    assert_eq!(
        (run(&mut term, start, &[0, 100, 140, 180]), shown(&term)),
        (None, BLUE.to_vec())
    );
}

#[test]
fn loading_animation_moves_on_to_a_frame_that_arrives_later() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=2"));
    let start = Instant::now();
    run(&mut term, start, &[0, 100, 140, 180]);
    feed(&mut term, &pixel("a=f,i=1,q=1", [9, 9, 9, 255]));
    run(&mut term, start, &[200]);
    assert_eq!(shown(&term), [9, 9, 9, 255]);
}

#[test]
fn animation_without_a_visible_placement_reports_no_next_change() {
    let mut term = fed(
        6,
        8,
        &[
            &pixel("a=t,i=1,q=1", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            &order("a=a,i=1,r=1,z=100,s=3,q=1"),
        ],
    );
    assert_eq!(term.animate(Instant::now()), None);
}

#[test]
fn animation_plays_on_the_row_that_the_bottom_cuts() {
    let mut term = fed(
        6,
        8,
        &[
            b"\x1b[6;1H\n",
            &pixel("a=T,i=1,q=1", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            &order("a=a,i=1,r=1,z=100,s=3,q=1"),
        ],
    );
    let start = Instant::now();
    term.scroll_pixels(20);
    let hidden = term.animate(start);
    term.scroll_pixels(-1);
    assert_eq!(term.visible_row(6).tiles()[0].picture.pixels, RED);
    assert_eq!(hidden, None);
    assert!(term.animate(start).is_some());
}

#[test]
fn screen_without_animations_reports_no_next_change() {
    assert_eq!(pair().animate(Instant::now()), None);
}

#[test]
fn frame_change_marks_only_the_rows_of_the_image() {
    let mut term = animation();
    feed(&mut term, &order("a=a,i=1,s=3"));
    let start = Instant::now();
    run(&mut term, start, &[0]);
    term.reset_damage();
    run(&mut term, start, &[100]);
    assert_eq!(
        (
            term.damage().is_full(),
            term.damage().line(0),
            term.damage().line(1)
        ),
        (false, true, false)
    );
}

#[test]
fn frame_change_keeps_the_serial_number_of_the_picture() {
    let mut term = animation();
    let serial = tiles(&term, 0)[0].picture.serial;
    jumped(&mut term, 2);
    assert_eq!(tiles(&term, 0)[0].picture.serial, serial);
}

#[test]
fn frame_change_reaches_a_placement_scrolled_back_into_view() {
    let mut term = animation();
    feed(&mut term, b"\r\n\n\n\n\n\n");
    feed(&mut term, &order("a=a,i=1,c=2,q=1"));
    term.scroll_display(6);
    term.animate(Instant::now());
    assert_eq!(term.grid().absolute(0).tiles()[0].picture.pixels, GREEN);
}

#[test]
fn composition_copies_a_rectangle_between_frames() {
    let mut term = wide(&[
        &kitty("a=f,i=1,s=2,v=1,q=1", &[GREEN, BLUE].concat()),
        &order("a=c,i=1,r=2,c=1,w=1,h=1,X=1,C=1,q=1"),
    ]);
    term.animate(Instant::now());
    assert_eq!(shown(&term), [BLUE, RED].concat());
}

#[test]
fn composition_blends_by_default() {
    let mut term = wide(&[
        &kitty("a=f,i=1,s=2,v=1,q=1", &[[0; 4], BLUE].concat()),
        &order("a=c,i=1,r=2,c=1,q=1"),
    ]);
    term.animate(Instant::now());
    assert_eq!(shown(&term), [RED, BLUE].concat());
}

#[test]
fn composition_inside_one_frame_copies_between_separate_rectangles() {
    let mut term = wide(&[
        &pixel("a=f,i=1,r=1,x=1,q=1", GREEN),
        &order("a=c,i=1,r=1,c=1,w=1,X=1,q=1"),
    ]);
    term.animate(Instant::now());
    assert_eq!(shown(&term), [GREEN, GREEN].concat());
}

#[test]
fn composition_of_an_unknown_frame_is_reported_missing() {
    let mut term = wide(&[&order("a=c,i=1,r=2,c=1")]);
    assert_eq!(reply(&mut term), answer(1, NO_FRAME));
}

#[test]
fn composition_of_an_unknown_image_is_reported_missing() {
    assert_eq!(answered(&[&order("a=c,i=1,r=1,c=1")]), answer(1, MISSING));
}

#[test]
fn composition_outside_the_image_is_rejected() {
    let mut term = wide(&[&pixel("a=f,i=1,q=1", GREEN), &order("a=c,i=1,r=2,c=1,x=1")]);
    assert_eq!(
        reply(&mut term),
        answer(1, "EINVAL:the rectangle is outside the image")
    );
}

#[test]
fn composition_of_overlapping_rectangles_in_one_frame_is_rejected() {
    let mut term = wide(&[&order("a=c,i=1,r=1,c=1")]);
    assert_eq!(reply(&mut term), answer(1, "EINVAL:the rectangles overlap"));
}

#[test]
fn deleting_frames_returns_to_the_root_frame() {
    let mut term = animation();
    jumped(&mut term, 2);
    feed(&mut term, &order("a=d,d=f,i=1"));
    term.animate(Instant::now());
    assert_eq!(shown(&term), RED);
}

#[test]
fn deleted_frames_cannot_be_chosen() {
    let mut term = animation();
    feed(&mut term, &order("a=d,d=F,i=1"));
    feed(&mut term, &order("a=a,i=1,c=2"));
    assert_eq!(reply(&mut term), answer(1, NO_FRAME));
}

#[test]
fn sending_the_image_again_drops_its_frames() {
    let mut term = animation();
    feed(&mut term, &pixel("a=t,i=1,q=1", RED));
    feed(&mut term, &order("a=a,i=1,c=2"));
    assert_eq!(reply(&mut term), answer(1, NO_FRAME));
}

#[test]
fn source_rectangle_selects_part_of_the_image() {
    let term = fed(6, 8, &[&checkered("a=T,x=1,y=2,w=2,h=1")]);
    assert_eq!(
        tiles(&term, 0)[0].picture.pixels,
        [10, 20, 0, 255, 20, 20, 0, 255]
    );
}

#[test]
fn source_rectangle_is_clipped_to_the_image() {
    let term = fed(6, 8, &[&checkered("a=T,x=3,y=3,w=100,h=100")]);
    assert_eq!(tiles(&term, 0)[0].picture.pixels, [30, 30, 0, 255]);
}

#[test]
fn source_rectangle_outside_the_image_is_rejected() {
    assert_eq!(
        answered(&[&checkered("a=T,i=1,x=10")]),
        answer(1, "EINVAL:the source rectangle is outside the image")
    );
}

#[test]
fn column_count_scales_the_image_and_keeps_its_shape() {
    let term = fed(6, 8, &[&solid("a=T,c=2", 10, 10)]);
    assert_eq!(size(&term), (20, 20));
}

#[test]
fn row_count_scales_the_image_and_keeps_its_shape() {
    let term = fed(6, 8, &[&solid("a=T,r=2", 10, 10)]);
    assert_eq!(size(&term), (40, 40));
}

#[test]
fn columns_and_rows_letterbox_a_wide_image() {
    let term = fed(6, 8, &[&solid("a=T,c=2,r=2", 20, 10)]);
    let picture = &tiles(&term, 0)[0].picture;
    assert_eq!(
        (
            picture.width,
            picture.height,
            picture.pixels[3],
            picture.pixels[15 * 20 * 4 + 3],
            picture.pixels[25 * 20 * 4 + 3]
        ),
        (20, 40, 0, 255, 0)
    );
}

#[test]
fn columns_and_rows_pillarbox_a_tall_image() {
    let term = fed(6, 8, &[&solid("a=T,c=4,r=2", 10, 40)]);
    let picture = &tiles(&term, 0)[0].picture;
    assert_eq!(
        (
            picture.width,
            picture.height,
            picture.pixels[3],
            picture.pixels[15 * 4 + 3],
            picture.pixels[25 * 4 + 3]
        ),
        (40, 40, 0, 255, 0)
    );
}

#[test]
fn cursor_moves_by_the_requested_columns_and_rows() {
    let term = fed(6, 8, &[&solid("a=T,c=3,r=2", 10, 10)]);
    assert_eq!(cursor(&term), (1, 3));
}

#[test]
fn column_count_past_the_size_limit_is_clamped() {
    let term = fed(6, 8, &[&solid("a=T,C=1,c=1000", 100, 1)]);
    assert_eq!(size(&term), (4090, 40));
}

#[test]
fn row_count_past_the_size_limit_is_clamped() {
    let term = fed(6, 8, &[&solid("a=T,C=1,r=1000", 1, 100)]);
    assert_eq!(size(&term), (40, 4080));
}

#[test]
fn scaled_side_never_drops_below_one_pixel() {
    let term = fed(6, 8, &[&solid("a=T,c=1", 100, 1)]);
    assert_eq!(size(&term), (10, 1));
}

#[test]
fn scaled_side_never_exceeds_the_size_limit() {
    let term = fed(6, 8, &[&solid("a=T,C=1,r=204", 2, 1)]);
    assert_eq!(size(&term), (4096, 4080));
}

#[test]
fn cell_offset_shifts_the_image_inside_its_first_cell() {
    let term = fed(6, 8, &[&solid("a=T,X=3,Y=5", 10, 20)]);
    assert_eq!(
        [&tiles(&term, 0)[0], &tiles(&term, 1)[0]].map(|tile| (
            tile.left,
            tile.top,
            tile.y,
            tile.height
        )),
        [(3, 5, 0, 15), (3, 0, 15, 5)]
    );
}

#[test]
fn cell_offsets_stay_inside_the_cell() {
    let term = fed(6, 8, &[&solid("a=T,X=50,Y=50", 10, 20)]);
    assert_eq!((tiles(&term, 0)[0].left, tiles(&term, 0)[0].top), (9, 19));
}

#[test]
fn tile_reports_the_columns_it_touches() {
    let term = fed(6, 8, &[b"\x1b[1;3H", &solid("a=T,X=3", 10, 20)]);
    assert_eq!(tiles(&term, 0)[0].columns(), 2..4);
}

#[test]
fn tile_records_the_cell_size_it_was_placed_with() {
    let term = fed(6, 8, &[&solid("a=T", 10, 20)]);
    assert_eq!(tiles(&term, 0)[0].cell, [10, 20]);
}

#[test]
fn same_placement_id_moves_the_placement() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,p=2", 10, 20),
            b"\x1b[4;1H",
            &kitty("a=p,i=1,p=2", &[]),
        ],
    );
    assert_eq!(counts(&term), [0, 0, 0, 1, 0, 0]);
}

#[test]
fn placements_without_a_placement_id_accumulate() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1", 10, 20),
            b"\x1b[1;1H",
            &kitty("a=p,i=1", &[]),
        ],
    );
    assert_eq!(counts(&term), [2, 0, 0, 0, 0, 0]);
}

#[test]
fn sending_an_image_id_again_removes_its_placements() {
    let term = fed(
        6,
        8,
        &[&solid("a=T,i=1", 10, 20), &solid("a=t,i=1", 10, 20)],
    );
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn unicode_placeholder_placement_is_acknowledged() {
    assert_eq!(answered(&[&solid("a=T,i=1,U=1", 1, 1)]), answer(1, "OK"));
}

#[test]
fn virtual_placement_leaves_the_cursor_in_place() {
    assert_eq!(cursor(&hollow("i=1,c=2,r=2", "")), (0, 0));
}

#[test]
fn virtual_placement_puts_no_tile_on_the_rows() {
    assert_eq!(counts(&hollow("i=1,c=2,r=2", "")), [0; 6]);
}

#[test]
fn virtual_placement_fits_the_image_into_its_cells() {
    let term = hollow(
        "i=1,c=3,r=1",
        &format!("\x1b[38;5;1m{}", placeholder(&[0, 0])),
    );
    let picture = &term.placeholder_tiles(0)[0].picture;
    assert_eq!((picture.width, picture.height), (30, 20));
}

#[test]
fn put_with_the_unicode_flag_creates_a_virtual_placement() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=t,i=1,q=2", 10, 10),
            &order("a=p,U=1,i=1,c=2,r=2,q=2"),
            format!("\x1b[38;5;1m{}", placeholder(&[0, 0])).as_bytes(),
        ],
    );
    assert_eq!(seated(&term, 0), [(0, 0, 0)]);
}

#[test]
fn placeholder_takes_the_image_id_from_a_256_color_foreground() {
    let term = hollow(
        "i=42,c=2,r=2",
        &format!("\x1b[38;5;42m{}", placeholder(&[0, 0])),
    );
    assert_eq!(seated(&term, 0), [(0, 0, 0)]);
}

#[test]
fn placeholder_takes_the_image_id_from_a_24_bit_foreground() {
    let term = hollow(
        "i=66051,c=2,r=2",
        &format!("\x1b[38;2;1;2;3m{}", placeholder(&[0, 0])),
    );
    assert_eq!(seated(&term, 0), [(0, 0, 0)]);
}

#[test]
fn placeholder_of_another_image_id_shows_nothing() {
    let term = hollow(
        "i=42,c=2,r=2",
        &format!("\x1b[38;5;41m{}", placeholder(&[0, 0])),
    );
    assert_eq!(seated(&term, 0), []);
}

#[test]
fn third_diacritic_gives_the_most_significant_byte_of_the_image_id() {
    let term = hollow(
        "i=33554474,c=2,r=2",
        &format!("\x1b[38;5;42m{}", placeholder(&[0, 0, 2])),
    );
    assert_eq!(seated(&term, 0), [(0, 0, 0)]);
}

#[test]
fn underline_color_selects_the_placement() {
    let mut term = hollow("i=1,p=1,c=1,r=1", "");
    feed(&mut term, &order("a=p,U=1,i=1,p=2,c=2,r=1,q=2"));
    feed(
        &mut term,
        format!("\x1b[38;5;1;58;5;1m{}", placeholder(&[0, 0])).as_bytes(),
    );
    assert_eq!(term.placeholder_tiles(0)[0].picture.width, 10);
}

#[test]
fn placeholder_without_an_underline_color_uses_the_newest_placement() {
    let mut term = hollow("i=1,p=1,c=1,r=1", "");
    feed(&mut term, &order("a=p,U=1,i=1,p=2,c=2,r=1,q=2"));
    feed(
        &mut term,
        format!("\x1b[38;5;1m{}", placeholder(&[0, 0])).as_bytes(),
    );
    assert_eq!(term.placeholder_tiles(0)[0].picture.width, 20);
}

#[test]
fn underline_color_of_an_unknown_placement_shows_nothing() {
    let term = hollow(
        "i=1,p=1,c=2,r=2",
        &format!("\x1b[38;5;1;58;5;9m{}", placeholder(&[0, 0])),
    );
    assert_eq!(seated(&term, 0), []);
}

#[test]
fn row_and_column_diacritics_pick_the_cell_of_the_image() {
    let term = hollow(
        "i=42,c=2,r=2",
        &format!(
            "\x1b[38;5;42m{}{}\r\n{}{}",
            placeholder(&[0, 0]),
            placeholder(&[0, 1]),
            placeholder(&[1, 0]),
            placeholder(&[1, 1])
        ),
    );
    assert_eq!(
        [seated(&term, 0), seated(&term, 1)],
        [[(0, 0, 0), (1, 10, 0)], [(0, 0, 20), (1, 10, 20)]]
    );
}

#[test]
fn placeholder_without_diacritics_continues_the_cell_to_its_left() {
    let term = hollow(
        "i=1,c=3,r=1",
        &format!("\x1b[38;5;1m{}{}", placeholder(&[0, 1]), placeholder(&[])),
    );
    assert_eq!(seated(&term, 0), [(0, 10, 0), (1, 20, 0)]);
}

#[test]
fn placeholder_with_only_a_row_takes_the_next_column() {
    let term = hollow(
        "i=1,c=2,r=2",
        &format!("\x1b[38;5;1m{}{}", placeholder(&[1, 0]), placeholder(&[1])),
    );
    assert_eq!(seated(&term, 0), [(0, 0, 20), (1, 10, 20)]);
}

#[test]
fn placeholder_with_only_a_row_starts_over_on_another_row() {
    let term = hollow(
        "i=1,c=2,r=2",
        &format!("\x1b[38;5;1m{}{}", placeholder(&[0, 1]), placeholder(&[1])),
    );
    assert_eq!(seated(&term, 0), [(0, 10, 0), (1, 0, 20)]);
}

#[test]
fn placeholder_with_a_row_and_a_column_keeps_the_high_byte_of_its_left_cell() {
    let term = hollow(
        "i=33554474,c=2,r=1",
        &format!(
            "\x1b[38;5;42m{}{}",
            placeholder(&[0, 0, 2]),
            placeholder(&[0, 1])
        ),
    );
    assert_eq!(seated(&term, 0), [(0, 0, 0), (1, 10, 0)]);
}

#[test]
fn placeholder_with_a_row_and_a_column_apart_from_its_left_cell_drops_the_high_byte() {
    let term = hollow(
        "i=33554474,c=3,r=1",
        &format!(
            "\x1b[38;5;42m{}{}",
            placeholder(&[0, 0, 2]),
            placeholder(&[0, 2])
        ),
    );
    assert_eq!(seated(&term, 0), [(0, 0, 0)]);
}

#[test]
fn row_diacritics_alone_fill_a_placement_of_two_rows_and_three_columns() {
    let term = hollow(
        "i=42,c=3,r=2",
        &format!(
            "\x1b[38;5;42m{0}{1}{1}\r\n{2}{1}{1}",
            placeholder(&[0]),
            placeholder(&[]),
            placeholder(&[1])
        ),
    );
    assert_eq!(
        [seated(&term, 0), seated(&term, 1)],
        [
            [(0, 0, 0), (1, 10, 0), (2, 20, 0)],
            [(0, 0, 20), (1, 10, 20), (2, 20, 20)]
        ]
    );
}

#[test]
fn placeholder_outside_the_placement_shows_nothing() {
    let term = hollow(
        "i=1,c=1,r=1",
        &format!("\x1b[38;5;1m{}", placeholder(&[0, 1])),
    );
    assert_eq!(seated(&term, 0), []);
}

#[test]
fn placeholder_does_not_continue_a_cell_of_another_color() {
    let mut term = hollow("i=42,c=2,r=1", "");
    feed(&mut term, &solid("a=T,U=1,q=2,i=43,c=2,r=1", 10, 10));
    feed(
        &mut term,
        format!(
            "\x1b[38;5;42m{}\x1b[38;5;43m{}",
            placeholder(&[0, 1]),
            placeholder(&[])
        )
        .as_bytes(),
    );
    assert_eq!(seated(&term, 0), [(0, 10, 0), (1, 0, 0)]);
}

#[test]
fn placeholder_does_not_continue_a_cell_past_other_text() {
    let term = hollow(
        "i=1,c=3,r=1",
        &format!("\x1b[38;5;1m{}x{}", placeholder(&[0, 1]), placeholder(&[])),
    );
    assert_eq!(seated(&term, 0), [(0, 10, 0), (2, 0, 0)]);
}

#[test]
fn placeholder_keeps_its_diacritics_without_drawing_them() {
    let term = hollow("i=1,c=2,r=2", &placeholder(&[0, 1]));
    let row = term.grid().row(0);
    assert_eq!(
        (row.cells()[0].is_marked(), row.marks(0).count()),
        (false, 2)
    );
}

#[test]
fn placeholder_text_moves_the_cursor_one_cell_each() {
    let term = hollow("i=1,c=2,r=2", &placeholder(&[0, 0]).repeat(2));
    assert_eq!(cursor(&term), (0, 2));
}

#[test]
fn writing_over_a_placeholder_removes_its_image_cell() {
    let term = hollow(
        "i=1,c=2,r=2",
        &format!(
            "\x1b[38;5;1m{}{}\rx",
            placeholder(&[0, 0]),
            placeholder(&[0, 1])
        ),
    );
    assert_eq!(seated(&term, 0), [(1, 10, 0)]);
}

#[test]
fn placeholder_scrolled_into_the_history_shows_its_image_cell() {
    let mut term = hollow(
        "i=1,c=2,r=2",
        &format!("\x1b[38;5;1m{}\r\n\n\n\n\n\n", placeholder(&[0, 0])),
    );
    term.scroll_display(6);
    assert_eq!(seated(&term, 0), [(0, 0, 0)]);
}

#[test]
fn virtual_placement_marks_the_whole_screen() {
    let mut term = term(6, 8);
    term.reset_damage();
    feed(&mut term, &solid("a=T,U=1,q=2,i=1,c=2,r=2", 10, 10));
    assert!(term.damage().is_full());
}

#[test]
fn delete_by_id_removes_a_virtual_placement() {
    assert!(!erased("a=d,d=i,i=1"));
}

#[test]
fn uppercase_delete_by_id_removes_a_virtual_placement() {
    assert!(!erased("a=d,d=I,i=1"));
}

#[test]
fn delete_by_id_range_removes_a_virtual_placement() {
    assert!(!erased("a=d,d=r,x=1,y=3"));
}

#[test]
fn delete_by_an_id_range_around_another_image_keeps_a_virtual_placement() {
    assert!(erased("a=d,d=R,x=2,y=3"));
}

#[test]
fn delete_by_number_removes_a_virtual_placement() {
    let mut term = fed(6, 8, &[&solid("a=T,U=1,q=2,I=7,c=1,r=1", 10, 10)]);
    feed(&mut term, &order("a=d,d=n,I=7"));
    assert!(!term.has_virtual_placements());
}

#[test]
fn delete_by_id_and_placement_keeps_the_other_virtual_placement() {
    let mut term = hollow("i=1,p=1,c=1,r=1", "");
    feed(&mut term, &order("a=p,U=1,i=1,p=2,c=2,r=1,q=2"));
    feed(&mut term, &order("a=d,d=i,i=1,p=2"));
    feed(
        &mut term,
        format!("\x1b[38;5;1m{}", placeholder(&[0, 0])).as_bytes(),
    );
    assert_eq!(term.placeholder_tiles(0)[0].picture.width, 10);
}

#[test]
fn deletes_by_position_depth_or_frame_keep_virtual_placements() {
    let kept: Vec<bool> = "aAcCpPqQxXyYzZfF"
        .chars()
        .map(|kind| erased(&format!("a=d,d={kind},x=1,y=1")))
        .collect();
    assert_eq!(kept, [true; 16]);
}

#[test]
fn uppercase_delete_keeps_the_image_of_a_remaining_virtual_placement() {
    let mut term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,q=2", 10, 20),
            &order("a=p,U=1,i=1,c=1,r=1,q=2"),
            &order("a=d,d=A"),
        ],
    );
    assert!(kept(&mut term, 1));
}

#[test]
fn sending_the_image_again_removes_its_virtual_placements() {
    let mut term = hollow("i=1,c=2,r=2", "");
    feed(&mut term, &solid("a=t,i=1,q=2", 10, 10));
    assert!(!term.has_virtual_placements());
}

#[test]
fn virtual_placement_replaces_a_displayed_one_with_the_same_placement_id() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,p=3,q=2", 10, 20),
            &order("a=p,U=1,i=1,p=3,c=1,r=1,q=2"),
        ],
    );
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn displayed_placement_with_the_same_placement_id_replaces_a_virtual_one() {
    let mut term = hollow("i=1,p=3,c=2,r=1", "");
    feed(&mut term, &order("a=p,i=1,p=3,q=2"));
    assert!(!term.has_virtual_placements());
}

#[test]
fn frame_change_reaches_a_virtual_placement() {
    let mut term = fed(
        6,
        8,
        &[
            &pixel("a=T,U=1,i=1,c=1,r=1,q=2", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            format!("\x1b[38;5;1m{}", placeholder(&[0, 0])).as_bytes(),
        ],
    );
    feed(&mut term, &order("a=a,i=1,c=2,q=1"));
    term.animate(Instant::now());
    let start = (10 * 10 + 5) * 4;
    assert_eq!(
        term.placeholder_tiles(0)[0].picture.pixels[start..start + 4],
        GREEN
    );
}

#[test]
fn animation_shown_through_a_placeholder_reports_its_next_change() {
    let mut term = fed(
        6,
        8,
        &[
            &pixel("a=T,U=1,i=1,c=1,r=1,q=2", RED),
            &pixel("a=f,i=1,q=1", GREEN),
            &order("a=a,i=1,r=1,z=100,s=3,q=1"),
            format!("\x1b[38;5;1m{}", placeholder(&[0, 0])).as_bytes(),
        ],
    );
    assert!(term.animate(Instant::now()).is_some());
}

#[test]
fn tile_keeps_the_z_index_of_its_placement() {
    let term = fed(6, 8, &[&solid("a=T,z=-5", 10, 20)]);
    assert_eq!(tiles(&term, 0)[0].depth, -5);
}

#[test]
fn placement_without_a_z_index_has_depth_zero() {
    let term = fed(6, 8, &[&solid("a=T", 10, 20)]);
    assert_eq!(tiles(&term, 0)[0].depth, 0);
}

#[test]
fn z_index_below_32_bits_becomes_the_smallest_one() {
    let term = fed(6, 8, &[&solid("a=T,z=-4294967296", 10, 20)]);
    assert_eq!(tiles(&term, 0)[0].depth, i32::MIN);
}

#[test]
fn placeholder_tile_keeps_the_z_index_of_its_virtual_placement() {
    let term = hollow(
        "i=1,c=1,r=1,z=-2",
        &format!("\x1b[38;5;1m{}", placeholder(&[0, 0])),
    );
    assert_eq!(term.placeholder_tiles(0)[0].depth, -2);
}

#[test]
fn relative_placement_starts_at_the_first_cell_of_its_parent() {
    let term = family(&["a=p,i=2,P=1,Q=1,q=2"]);
    assert_eq!(relatives(&term), [(2, 3)]);
}

#[test]
fn relative_placement_is_shifted_by_cells() {
    let term = family(&["a=p,i=2,P=1,Q=1,H=2,V=-1,q=2"]);
    assert_eq!(relatives(&term), [(1, 5)]);
}

#[test]
fn relative_placement_puts_no_tile_on_the_rows() {
    let term = family(&["a=p,i=2,P=1,V=1,q=2"]);
    assert_eq!(counts(&term), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn relative_placement_keeps_its_z_index() {
    let term = family(&["a=p,i=2,P=1,z=-7,q=2"]);
    assert_eq!(term.relative_tiles()[0].1.depth, -7);
}

#[test]
fn relative_placement_is_cut_at_the_edges_of_the_screen() {
    let cut = |shift: &str| {
        family(&[&format!("a=p,i=3,P=1,q=2,{shift}")])
            .relative_tiles()
            .iter()
            .map(|(line, tile)| (*line, tile.column, tile.x, tile.y, tile.width))
            .collect::<Vec<_>>()
    };
    assert_eq!(cut("H=-4,V=-3"), [(0, 0, 10, 20, 20)]);
    assert_eq!(cut("H=3,V=3"), [(5, 6, 0, 0, 20)]);
}

#[test]
fn relative_placement_off_the_screen_has_no_tiles() {
    let term = family(&["a=p,i=2,P=1,H=-4,q=2"]);
    assert_eq!(relatives(&term), []);
}

#[test]
fn pixel_offset_of_a_relative_placement_is_kept_past_the_left_edge() {
    let term = family(&["a=p,i=3,P=1,X=5,H=-4,q=2"]);
    let tile = &term.relative_tiles()[0].1;
    assert_eq!((tile.column, tile.left, tile.x, tile.width), (0, 0, 5, 25));
}

#[test]
fn relative_placement_leaves_the_cursor_in_place() {
    let mut term = family(&[]);
    let before = cursor(&term);
    feed(&mut term, &order("a=p,i=3,P=1,C=0,q=2"));
    assert_eq!(cursor(&term), before);
}

#[test]
fn transmitted_image_can_be_placed_relative_to_another() {
    let mut term = family(&[]);
    feed(&mut term, &solid("a=T,i=4,P=1,H=1", 10, 20));
    assert_eq!(
        (reply(&mut term), relatives(&term)),
        (answer(4, "OK"), vec![(2, 4)])
    );
}

#[test]
fn relative_placement_of_a_missing_image_fails() {
    let mut term = family(&["a=p,i=9,P=1"]);
    assert_eq!(reply(&mut term), answer(9, MISSING));
}

#[test]
fn relative_placement_to_a_missing_image_fails() {
    let mut term = family(&["a=p,i=2,P=9"]);
    assert_eq!(reply(&mut term), answer(2, NO_PARENT));
}

#[test]
fn relative_placement_to_a_missing_placement_fails() {
    let mut term = family(&["a=p,i=2,P=1,Q=2"]);
    assert_eq!(reply(&mut term), answer(2, NO_PARENT));
}

#[test]
fn relative_placement_to_an_image_without_placements_fails() {
    let mut term = family(&["a=p,i=2,P=3"]);
    assert_eq!(reply(&mut term), answer(2, NO_PARENT));
}

#[test]
fn relative_placement_to_a_parent_scrolled_out_of_the_grid_fails() {
    let mut term = Term::new(2, 8, 0);
    term.set_cell_size(10, 20);
    feed(&mut term, &solid("a=T,i=1,q=2", 10, 20));
    feed(&mut term, &solid("a=T,i=2,P=1,q=2", 10, 20));
    feed(&mut term, b"\r\n\n\n");
    feed(&mut term, &solid("a=T,i=3,P=2", 10, 20));
    assert_eq!(reply(&mut term), answer(3, NO_PARENT));
}

#[test]
fn virtual_placement_cannot_be_relative() {
    let mut term = family(&["a=p,i=2,U=1,P=1"]);
    assert_eq!(
        reply(&mut term),
        answer(2, "EINVAL:a virtual placement cannot be relative")
    );
}

#[test]
fn placement_cannot_be_its_own_parent() {
    let mut term = family(&["a=p,i=1,p=1,P=1,Q=1"]);
    assert_eq!(
        (reply(&mut term), counts(&term)),
        (
            "\x1b_Gi=1,p=1;EINVAL:a placement cannot be its own parent\x1b\\".to_owned(),
            vec![0, 0, 1, 0, 0, 0]
        )
    );
}

#[test]
fn placement_cannot_be_relative_to_its_descendant() {
    let mut term = family(&["a=p,i=2,p=1,P=1,q=2", "a=p,i=1,p=1,P=2,Q=1"]);
    assert_eq!(
        (reply(&mut term), counts(&term), relatives(&term)),
        (
            "\x1b_Gi=1,p=1;ECYCLE:the parent is a descendant of this placement\x1b\\".to_owned(),
            vec![0, 0, 1, 0, 0, 0],
            vec![(2, 3)]
        )
    );
}

#[test]
fn chain_of_eight_relative_placements_is_accepted() {
    assert_eq!(chained(8), "");
}

#[test]
fn chain_of_nine_relative_placements_is_too_deep() {
    assert_eq!(
        chained(9),
        "\x1b_Gi=2,p=9;ETOODEEP:too many levels of relative placements\x1b\\"
    );
}

#[test]
fn relative_placement_follows_another_relative_one() {
    let term = family(&["a=p,i=2,p=1,P=1,H=1,q=2", "a=p,i=2,p=2,P=2,Q=1,V=1,q=2"]);
    assert_eq!(relatives(&term), [(2, 4), (3, 4)]);
}

#[test]
fn oldest_placement_of_an_image_is_the_parent_without_a_placement_id() {
    let mut term = family(&[]);
    feed(&mut term, b"\x1b[1;1H");
    feed(&mut term, &order("a=p,i=1,p=2,q=2"));
    feed(&mut term, &order("a=p,i=2,P=1,q=2"));
    assert_eq!(relatives(&term), [(2, 3)]);
}

#[test]
fn relative_placement_follows_a_parent_that_is_placed_again() {
    let mut term = family(&["a=p,i=2,P=1,H=1,q=2"]);
    feed(&mut term, b"\x1b[5;2H");
    feed(&mut term, &order("a=p,i=1,p=1,q=2"));
    assert_eq!(relatives(&term), [(4, 2)]);
}

#[test]
fn relative_placement_placed_again_takes_its_new_place() {
    let term = family(&["a=p,i=2,p=1,P=1,H=1,q=2", "a=p,i=2,p=1,P=1,H=3,q=2"]);
    assert_eq!(relatives(&term), [(2, 6)]);
}

#[test]
fn relative_placement_placed_at_the_cursor_leaves_its_parent() {
    let mut term = family(&["a=p,i=2,p=1,P=1,q=2"]);
    feed(&mut term, b"\x1b[1;1H");
    feed(&mut term, &order("a=p,i=2,p=1,q=2"));
    assert_eq!(
        (term.has_relative_placements(), counts(&term)),
        (false, vec![1, 0, 1, 0, 0, 0])
    );
}

#[test]
fn relative_placement_scrolls_with_its_parent() {
    let mut term = family(&["a=p,i=2,P=1,V=1,q=2"]);
    feed(&mut term, b"\x1b[6;1H\n");
    assert_eq!(relatives(&term), [(2, 3)]);
}

#[test]
fn relative_placement_below_a_parent_in_the_history_stays_visible() {
    let mut term = family(&["a=p,i=2,P=1,V=2,q=2"]);
    feed(&mut term, b"\x1b[6;1H\n\n\n\n");
    assert_eq!(relatives(&term), [(0, 3)]);
}

#[test]
fn relative_placement_scrolled_into_the_history_shows_when_scrolled_back() {
    let mut term = family(&["a=p,i=2,P=1,q=2"]);
    feed(&mut term, b"\x1b[6;1H\n\n\n\n");
    let below = relatives(&term);
    term.scroll_display(4);
    assert_eq!((below, relatives(&term)), (vec![], vec![(2, 3)]));
}

#[test]
fn relative_placement_shows_on_the_row_that_the_bottom_cuts() {
    let mut term = family(&["a=p,i=2,P=1,V=4,q=2"]);
    feed(&mut term, b"\x1b[6;1H\n");
    term.scroll_pixels(7);
    let cut = relatives(&term);
    term.scroll_to(1);
    assert_eq!((cut, relatives(&term)), (vec![(6, 3)], vec![]));
}

#[test]
fn relative_placement_of_the_main_screen_is_hidden_on_the_alternate_one() {
    let mut term = family(&["a=p,i=2,P=1,q=2"]);
    feed(&mut term, b"\x1b[?1049h");
    let alternate = relatives(&term);
    feed(&mut term, b"\x1b[?1049l");
    assert_eq!((alternate, relatives(&term)), (vec![], vec![(2, 3)]));
}

#[test]
fn relative_placement_to_a_placeholder_starts_at_its_first_line_and_column() {
    let mut term = hollow(
        "i=1,c=2,r=2",
        &format!(
            "\x1b[38;5;1m\x1b[2;4H{}\x1b[3;3H{}",
            placeholder(&[0, 1]),
            placeholder(&[1, 0])
        ),
    );
    feed(&mut term, &solid("a=T,i=2,P=1,q=2", 10, 20));
    assert_eq!(relatives(&term), [(1, 2)]);
}

#[test]
fn relative_placement_to_a_virtual_one_without_placeholders_is_hidden() {
    let mut term = hollow("i=1,c=2,r=2", "");
    feed(&mut term, &solid("a=T,i=2,P=1", 10, 20));
    assert_eq!(
        (
            reply(&mut term),
            term.has_relative_placements(),
            relatives(&term)
        ),
        (answer(2, "OK"), true, vec![])
    );
}

#[test]
fn deleting_the_parent_removes_every_descendant() {
    let term = family(&[
        "a=p,i=2,p=1,P=1,q=2",
        "a=p,i=2,p=2,P=2,Q=1,q=2",
        "a=d,d=i,i=1",
    ]);
    assert!(!term.has_relative_placements());
}

#[test]
fn deleting_the_parent_frees_an_image_that_has_no_placement_left() {
    let mut term = family(&["a=p,i=2,P=1,q=2", "a=d,d=i,i=1"]);
    assert_eq!((kept(&mut term, 1), kept(&mut term, 2)), (true, false));
}

#[test]
fn deleting_the_parent_keeps_an_image_with_another_placement() {
    let mut term = family(&["a=p,i=2,p=1,P=1,q=2", "a=p,i=2,p=2,q=2", "a=d,d=i,i=1"]);
    assert!(kept(&mut term, 2));
}

#[test]
fn sending_the_image_of_the_parent_again_removes_its_children() {
    let mut term = family(&["a=p,i=2,P=1,q=2"]);
    feed(&mut term, &solid("a=t,i=1,q=2", 10, 20));
    assert!(!term.has_relative_placements());
}

#[test]
fn sending_the_image_of_a_relative_placement_again_removes_it() {
    let mut term = family(&["a=p,i=2,P=1,q=2"]);
    feed(&mut term, &solid("a=t,i=2,q=2", 10, 20));
    assert!(!term.has_relative_placements());
}

#[test]
fn delete_commands_reach_relative_placements() {
    let removed = |control: &str| {
        !family(&["a=p,i=2,p=5,P=1,H=2,V=1,z=4,q=2", control]).has_relative_placements()
    };
    for control in [
        "a=d,d=i,i=2",
        "a=d,d=i,i=2,p=5",
        "a=d,d=r,x=2,y=3",
        "a=d,d=p,x=6,y=4",
        "a=d,d=q,x=6,y=4,z=4",
        "a=d,d=x,x=6",
        "a=d,d=y,y=4",
        "a=d,d=z,z=4",
    ] {
        assert!(removed(control), "{control}");
    }
}

#[test]
fn delete_commands_for_other_placements_keep_relative_ones() {
    let kept = |control: &str| {
        family(&["a=p,i=2,p=5,P=1,H=2,V=1,z=4,q=2", control]).has_relative_placements()
    };
    for control in [
        "a=d,d=i,i=2,p=1",
        "a=d,d=p,x=1,y=1",
        "a=d,d=q,x=6,y=4",
        "a=d,d=x,x=1",
        "a=d,d=y,y=1",
        "a=d,d=z,z=-4",
    ] {
        assert!(kept(control), "{control}");
    }
}

#[test]
fn delete_at_the_cursor_removes_a_relative_placement_under_it() {
    let mut term = family(&["a=p,i=2,P=1,H=2,q=2"]);
    feed(&mut term, b"\x1b[3;6H");
    feed(&mut term, &order("a=d,d=c"));
    assert_eq!(
        (term.has_relative_placements(), counts(&term)),
        (false, vec![0, 0, 1, 0, 0, 0])
    );
}

#[test]
fn lowercase_delete_keeps_the_image_of_a_relative_placement() {
    let mut term = family(&["a=p,i=2,P=1,q=2", "a=d,d=i,i=2"]);
    assert!(kept(&mut term, 2));
}

#[test]
fn uppercase_delete_frees_the_image_of_a_relative_placement() {
    let mut term = family(&["a=p,i=2,P=1,V=1,q=2", "a=d,d=Y,y=4"]);
    assert_eq!((kept(&mut term, 1), kept(&mut term, 2)), (true, false));
}

#[test]
fn uppercase_delete_keeps_the_image_of_a_remaining_relative_placement() {
    let mut term = family(&[
        "a=p,i=2,p=1,P=1,V=1,q=2",
        "a=p,i=2,p=2,q=2",
        "a=d,d=I,i=2,p=2",
    ]);
    assert!(kept(&mut term, 2));
}

#[test]
fn erasing_the_whole_screen_removes_relative_placements() {
    let mut term = family(&["a=p,i=2,P=1,V=2,q=2"]);
    feed(&mut term, b"\x1b[6;1H\n\n\n\n\x1b[2J");
    assert!(!term.has_relative_placements());
}

#[test]
fn frame_change_reaches_a_relative_placement() {
    let mut term = family(&[]);
    feed(&mut term, &pixel("a=T,i=4,P=1,q=2", RED));
    feed(&mut term, &pixel("a=f,i=4,q=1", GREEN));
    feed(&mut term, &order("a=a,i=4,c=2,q=1"));
    term.animate(Instant::now());
    assert_eq!(term.relative_tiles()[0].1.picture.pixels, GREEN);
}

#[test]
fn animation_of_a_relative_placement_reports_its_next_change() {
    let mut term = family(&[]);
    feed(&mut term, &pixel("a=T,i=4,P=1,q=2", RED));
    feed(&mut term, &pixel("a=f,i=4,q=1", GREEN));
    feed(&mut term, &order("a=a,i=4,r=1,z=100,s=3,q=1"));
    assert!(term.animate(Instant::now()).is_some());
}

#[test]
fn full_reset_removes_relative_placements() {
    let mut term = family(&["a=p,i=2,P=1,q=2"]);
    feed(&mut term, b"\x1bc");
    assert!(!term.has_relative_placements());
}

#[test]
fn delete_without_a_target_removes_every_visible_placement() {
    assert_eq!(deleted("a=d"), [0; 6]);
}

#[test]
fn lowercase_delete_keeps_the_image_data() {
    let mut term = pair();
    feed(&mut term, &kitty("a=d", &[]));
    assert!(kept(&mut term, 1));
}

#[test]
fn uppercase_delete_frees_the_image_data() {
    let mut term = pair();
    feed(&mut term, &kitty("a=d,d=A", &[]));
    assert!(!kept(&mut term, 1));
}

#[test]
fn delete_by_id_removes_that_image_only() {
    assert_eq!(deleted("a=d,d=i,i=1"), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_by_id_without_an_id_removes_nothing() {
    assert_eq!(deleted("a=d,d=i"), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_by_id_and_placement_removes_one_placement() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,p=1", 10, 20),
            b"\x1b[3;1H",
            &kitty("a=p,i=1,p=2", &[]),
            &kitty("a=d,d=i,i=1,p=1", &[]),
        ],
    );
    assert_eq!(counts(&term), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn uppercase_delete_keeps_an_image_that_still_has_a_placement() {
    let mut term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,p=1", 10, 20),
            b"\x1b[3;1H",
            &kitty("a=p,i=1,p=2", &[]),
            &kitty("a=d,d=I,i=1,p=1", &[]),
        ],
    );
    term.take_reply();
    assert!(kept(&mut term, 1));
}

#[test]
fn uppercase_delete_by_id_frees_an_image_without_placements() {
    let mut term = fed(
        6,
        8,
        &[&solid("a=t,i=1", 10, 20), &kitty("a=d,d=I,i=1", &[])],
    );
    term.take_reply();
    assert!(!kept(&mut term, 1));
}

#[test]
fn delete_by_number_removes_the_newest_image_with_it() {
    let term = fed(
        6,
        8,
        &[&solid("a=T,I=4", 10, 20), &kitty("a=d,d=n,I=4", &[])],
    );
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn delete_by_an_unknown_number_removes_nothing() {
    let term = fed(
        6,
        8,
        &[&solid("a=T,I=4", 10, 20), &kitty("a=d,d=n,I=9", &[])],
    );
    assert_eq!(counts(&term), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn delete_at_the_cursor_removes_the_placement_under_it() {
    let mut term = pair();
    feed(&mut term, b"\x1b[3;4H");
    feed(&mut term, &kitty("a=d,d=c", &[]));
    assert_eq!(counts(&term), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn delete_at_a_cell_removes_the_placement_covering_it() {
    assert_eq!(deleted("a=d,d=p,x=4,y=3"), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn delete_at_a_cell_and_depth_matches_a_placement_without_a_z_index() {
    assert_eq!(deleted("a=d,d=q,x=4,y=3"), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn delete_at_a_cell_and_another_depth_removes_nothing() {
    assert_eq!(deleted("a=d,d=q,x=4,y=3,z=5"), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_by_column_removes_placements_crossing_it() {
    assert_eq!(deleted("a=d,d=x,x=1"), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_by_row_removes_placements_crossing_it() {
    assert_eq!(deleted("a=d,d=y,y=3"), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn delete_by_depth_removes_placements_without_a_z_index() {
    assert_eq!(deleted("a=d,d=z"), [0; 6]);
}

#[test]
fn delete_by_another_depth_removes_nothing() {
    assert_eq!(deleted("a=d,d=z,z=-1"), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_by_a_negative_depth_removes_the_placements_there() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,z=-1", 10, 20),
            b"\x1b[3;1H",
            &solid("a=T,i=2", 10, 20),
            &order("a=d,d=z,z=-1"),
        ],
    );
    assert_eq!(counts(&term), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_at_a_cell_and_depth_keeps_the_other_placement_there() {
    let term = fed(
        6,
        8,
        &[
            &solid("a=T,i=1,z=3,C=1", 10, 20),
            &solid("a=T,i=2,C=1", 10, 20),
            &order("a=d,d=q,x=1,y=1,z=3"),
        ],
    );
    assert_eq!(
        tiles(&term, 0)
            .iter()
            .map(|tile| tile.image)
            .collect::<Vec<_>>(),
        [2]
    );
}

#[test]
fn delete_by_depth_reaches_into_the_scrollback() {
    let term = fed(
        2,
        8,
        &[
            &solid("a=T,z=2", 10, 20),
            b"\r\n\n\n",
            &order("a=d,d=z,z=2"),
        ],
    );
    assert!(term.grid().absolute(0).tiles().is_empty());
}

#[test]
fn delete_by_id_range_removes_the_images_inside_it() {
    assert_eq!(deleted("a=d,d=r,x=2,y=5"), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn uppercase_delete_by_id_range_frees_only_those_images() {
    let mut term = pair();
    feed(&mut term, &kitty("a=d,d=R,x=2,y=5", &[]));
    assert_eq!((kept(&mut term, 1), kept(&mut term, 2)), (true, false));
}

#[test]
fn delete_of_animation_frames_removes_nothing() {
    assert_eq!(deleted("a=d,d=f"), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn delete_removes_every_row_of_a_placement() {
    let term = fed(6, 8, &[&solid("a=T", 10, 60), &kitty("a=d,d=y,y=2", &[])]);
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn delete_commands_leave_sixel_images() {
    let term = fed(6, 8, &[&sixel("!10~"), &kitty("a=d,d=A", &[])]);
    assert_eq!(counts(&term), [1, 0, 0, 0, 0, 0]);
}

#[test]
fn delete_does_not_reach_into_the_scrollback() {
    let term = fed(
        2,
        8,
        &[&solid("a=T", 10, 20), b"\r\n\n\n", &kitty("a=d", &[])],
    );
    assert_eq!(term.grid().absolute(0).tiles().len(), 1);
}

#[test]
fn erasing_the_whole_screen_removes_images() {
    let mut term = pair();
    feed(&mut term, b"\x1b[2J");
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn erasing_below_the_cursor_keeps_kitty_images() {
    let mut term = pair();
    feed(&mut term, b"\x1b[1;1H\x1b[J");
    assert_eq!(counts(&term), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn erasing_above_the_cursor_keeps_kitty_images() {
    let mut term = pair();
    feed(&mut term, b"\x1b[6;1H\x1b[1J");
    assert_eq!(counts(&term), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn erasing_below_the_cursor_removes_sixel_images() {
    let term = fed(6, 8, &[b"\x1b[3;1H", &sixel("!10~"), b"\x1b[1;1H\x1b[J"]);
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn erasing_part_of_a_line_removes_the_sixel_cells_in_it() {
    let term = fed(6, 8, &[&sixel("!30~"), b"\x1b[1;2H\x1b[K"]);
    assert_eq!(cuts(&term, 0), [(0, 0, 10)]);
}

#[test]
fn text_written_over_a_kitty_image_leaves_it() {
    let mut term = pair();
    feed(&mut term, b"\x1b[1;1Hx");
    assert_eq!(counts(&term), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn text_written_inside_a_sixel_image_splits_it() {
    let term = fed(6, 8, &[&sixel("!30~"), b"\x1b[1;2Hx"]);
    assert_eq!(cuts(&term, 0), [(0, 0, 10), (2, 20, 10)]);
}

#[test]
fn text_written_over_the_left_of_a_sixel_image_keeps_the_rest() {
    let term = fed(6, 8, &[&sixel("!25~"), b"\x1b[1;1Hx"]);
    assert_eq!(cuts(&term, 0), [(1, 10, 15)]);
}

#[test]
fn text_written_over_the_right_of_a_sixel_image_keeps_the_rest() {
    let term = fed(6, 8, &[&sixel("!25~"), b"\x1b[1;3Hx"]);
    assert_eq!(cuts(&term, 0), [(0, 0, 20)]);
}

#[test]
fn text_written_over_all_of_a_sixel_image_removes_it() {
    let term = fed(6, 8, &[&sixel("!30~"), b"\x1b[1;1Hxxx"]);
    assert_eq!(cuts(&term, 0), []);
}

#[test]
fn text_written_beside_a_sixel_image_leaves_it() {
    let term = fed(6, 8, &[&sixel("!30~"), b"\x1b[1;4Hx"]);
    assert_eq!(cuts(&term, 0), [(0, 0, 30)]);
}

#[test]
fn text_written_before_a_sixel_image_leaves_it() {
    let term = fed(6, 8, &[b"\x1b[1;3H", &sixel("!10~"), b"\x1b[1;1Hx"]);
    assert_eq!(cuts(&term, 0), [(2, 0, 10)]);
}

#[test]
fn images_scroll_into_the_history_with_their_rows() {
    let term = fed(2, 8, &[&solid("a=T", 10, 20), b"\r\n\n"]);
    assert_eq!(
        (term.grid().absolute(0).tiles().len(), counts(&term)),
        (1, vec![0, 0])
    );
}

#[test]
fn alternate_screen_starts_without_the_images_of_the_main_screen() {
    let mut term = pair();
    feed(&mut term, b"\x1b[?1049h");
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn main_screen_keeps_its_images_across_the_alternate_screen() {
    let mut term = pair();
    feed(&mut term, b"\x1b[?1049h\x1b[?1049l");
    assert_eq!(counts(&term), [1, 0, 1, 0, 0, 0]);
}

#[test]
fn alternate_screen_is_cleared_of_images_when_it_is_entered_again() {
    let term = fed(
        6,
        8,
        &[
            b"\x1b[?1049h",
            &solid("a=T", 10, 20),
            b"\x1b[?1049l\x1b[?1049h",
        ],
    );
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn full_reset_removes_images_and_their_data() {
    let mut term = pair();
    feed(&mut term, b"\x1bc");
    assert_eq!((counts(&term), kept(&mut term, 1)), (vec![0; 6], false));
}

#[test]
fn full_reset_keeps_the_cell_size() {
    let mut term = pair();
    feed(&mut term, b"\x1bc\x1b[16t");
    assert_eq!(reply(&mut term), "\x1b[6;20;10t");
}

#[test]
fn reflow_keeps_an_image_on_the_row_it_was_placed_on() {
    let mut term = fed(6, 8, &[b"\x1b[2;1H", &solid("a=T,C=1", 10, 20)]);
    term.resize(6, 4);
    assert_eq!(counts(&term), [0, 1, 0, 0, 0, 0]);
}

#[test]
fn reflow_keeps_an_image_on_an_empty_row_below_the_cursor() {
    let mut term = fed(
        6,
        8,
        &[b"\x1b[3;1H", &solid("a=T,C=1", 10, 20), b"\x1b[1;1H"],
    );
    term.resize(6, 4);
    assert_eq!(counts(&term), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn reflow_moves_an_image_with_the_text_of_its_row() {
    let mut term = fed(6, 4, &[b"abcdefgh\x1b[2;1H", &solid("a=T,C=1", 10, 20)]);
    term.resize(6, 2);
    assert_eq!(counts(&term), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn sixel_image_is_tiled_from_the_cursor_row() {
    let term = fed(6, 8, &[&sixel("!10~-!10~-!10~-!10~")]);
    assert_eq!(
        layout(&term)[..3],
        [vec![(0, 0, 10, 20)], vec![(0, 20, 10, 4)], vec![]]
    );
}

#[test]
fn cursor_moves_below_a_sixel_image_and_keeps_its_column() {
    let term = fed(6, 8, &[b"\x1b[1;3H", &sixel("!10~-!10~-!10~-!10~")]);
    assert_eq!(cursor(&term), (2, 2));
}

#[test]
fn sixel_background_is_painted_by_default() {
    let term = fed(6, 8, &[&sixel("\"1;1;2;1@")]);
    let background = term.palette().background;
    assert_eq!(
        tiles(&term, 0)[0].picture.pixels,
        [0, 0, 0, 255, background.r, background.g, background.b, 255]
    );
}

#[test]
fn sixel_background_stays_clear_when_transparency_is_requested() {
    let term = fed(6, 8, &[b"\x1bP0;1q\"1;1;2;1@\x1b\\"]);
    assert_eq!(
        tiles(&term, 0)[0].picture.pixels,
        [0, 0, 0, 255, 0, 0, 0, 0]
    );
}

#[test]
fn sixel_image_replaces_an_earlier_one_in_the_same_cells() {
    let term = fed(6, 8, &[&sixel("!10~"), b"\x1b[1;1H", &sixel("!10~")]);
    assert_eq!(
        tiles(&term, 0)
            .iter()
            .map(|tile| tile.picture.serial)
            .collect::<Vec<u64>>(),
        [2]
    );
}

#[test]
fn sixel_data_without_pixels_places_nothing() {
    let term = fed(6, 8, &[&sixel("")]);
    assert_eq!((counts(&term), cursor(&term)), (vec![0; 6], (0, 0)));
}

#[test]
fn device_control_string_with_an_intermediate_is_not_sixel() {
    let term = fed(6, 8, &[b"\x1bP$q~\x1b\\"]);
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn device_control_string_with_another_final_byte_is_not_sixel() {
    let term = fed(6, 8, &[b"\x1bPp~\x1b\\"]);
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn device_control_string_with_too_many_parameters_is_not_sixel() {
    let term = fed(
        6,
        8,
        &[format!("\x1bP{}q~\x1b\\", "1;".repeat(40)).as_bytes()],
    );
    assert_eq!(counts(&term), [0; 6]);
}

fn iterm(text: &str) -> Vec<u8> {
    format!("\x1b]1337;{text}\x07").into_bytes()
}

fn file(arguments: &str, data: &[u8]) -> Vec<u8> {
    iterm(&format!("File={arguments}:{}", encoded(data)))
}

fn inline(arguments: &str, data: &[u8]) -> Term {
    fed(6, 8, &[&file(arguments, data)])
}

fn untouched(term: &Term) -> bool {
    counts(term).iter().all(|&count| count == 0) && cursor(term) == (0, 0)
}

fn trailed(length: usize) -> Vec<u8> {
    let mut data = PNG.to_vec();
    data.resize(length, 0);
    data
}

#[test]
fn inline_png_is_shown_at_the_cursor() {
    let term = inline("inline=1", PNG);
    assert_eq!(layout(&term)[0], [(0, 0, 2, 2)]);
}

#[test]
fn inline_jpeg_is_shown() {
    assert_eq!(size(&inline("inline=1", JPEG)), (3, 2));
}

#[test]
fn inline_gif_is_shown() {
    assert_eq!(shown(&inline("inline=1", GIF)), [0, 255, 0, 255].repeat(6));
}

#[test]
fn inline_animated_gif_shows_its_first_frame() {
    assert_eq!(
        shown(&inline("inline=1", ANIMATED_GIF)),
        [255, 0, 0, 255].repeat(4)
    );
}

#[test]
fn inline_webp_is_shown() {
    assert_eq!(shown(&inline("inline=1", WEBP)), [0, 0, 255, 255].repeat(6));
}

#[test]
fn inline_animated_webp_shows_its_first_frame() {
    assert_eq!(
        shown(&inline("inline=1", ANIMATED_WEBP)),
        [255, 0, 0, 255].repeat(4)
    );
}

#[test]
fn inline_image_ends_with_the_string_terminator_too() {
    let term = fed(
        6,
        8,
        &[format!("\x1b]1337;File=inline=1:{}\x1b\\", encoded(PNG)).as_bytes()],
    );
    assert_eq!(size(&term), (2, 2));
}

#[test]
fn inline_image_keeps_its_own_size_when_both_sides_are_auto() {
    assert_eq!(
        size(&inline("inline=1;width=auto;height=auto", JPEG)),
        (3, 2)
    );
}

#[test]
fn inline_image_wider_than_the_window_is_shrunk_to_its_width() {
    let mut term = Term::new(6, 2, 100);
    term.set_cell_size(1, 1);
    feed(&mut term, &file("inline=1", JPEG));
    assert_eq!(size(&term), (2, 1));
}

#[test]
fn inline_width_in_cells_scales_the_height_with_it() {
    assert_eq!(size(&inline("inline=1;width=2", PNG)), (20, 20));
}

#[test]
fn inline_width_in_pixels_scales_the_height_with_it() {
    assert_eq!(size(&inline("inline=1;width=6px", PNG)), (6, 6));
}

#[test]
fn inline_width_in_percent_is_a_share_of_the_window_width() {
    assert_eq!(size(&inline("inline=1;width=50%", PNG)), (40, 40));
}

#[test]
fn inline_width_in_a_huge_percent_is_shrunk_to_the_picture_limit() {
    assert_eq!(
        size(&inline(
            "inline=1;width=4000000000%;height=1px;preserveAspectRatio=0",
            PNG
        )),
        (4096, 1)
    );
}

#[test]
fn inline_height_in_cells_scales_the_width_with_it() {
    assert_eq!(size(&inline("inline=1;height=1", PNG)), (20, 20));
}

#[test]
fn inline_height_in_pixels_scales_the_width_with_it() {
    assert_eq!(size(&inline("inline=1;height=4px", PNG)), (4, 4));
}

#[test]
fn inline_height_in_percent_is_a_share_of_the_window_height() {
    assert_eq!(size(&inline("inline=1;height=50%", PNG)), (60, 60));
}

#[test]
fn inline_width_that_is_not_a_number_counts_as_auto() {
    assert_eq!(size(&inline("inline=1;width=wide", PNG)), (2, 2));
}

#[test]
fn inline_width_of_zero_counts_as_auto() {
    assert_eq!(size(&inline("inline=1;width=0", PNG)), (2, 2));
}

#[test]
fn inline_image_in_a_wide_box_keeps_its_aspect_ratio() {
    assert_eq!(
        size(&inline("inline=1;width=30px;height=10px", JPEG)),
        (15, 10)
    );
}

#[test]
fn inline_image_in_a_tall_box_keeps_its_aspect_ratio() {
    assert_eq!(
        size(&inline("inline=1;width=30px;height=30px", JPEG)),
        (30, 20)
    );
}

#[test]
fn inline_image_without_its_aspect_ratio_fills_the_box() {
    assert_eq!(
        size(&inline(
            "inline=1;width=30px;height=30px;preserveAspectRatio=0",
            JPEG
        )),
        (30, 30)
    );
}

#[test]
fn inline_image_with_its_aspect_ratio_asked_for_keeps_it() {
    assert_eq!(
        size(&inline(
            "inline=1;width=30px;height=30px;preserveAspectRatio=1",
            JPEG
        )),
        (30, 20)
    );
}

#[test]
fn inline_image_larger_than_the_picture_limit_is_shrunk_to_it() {
    assert_eq!(
        size(&inline(
            "inline=1;width=5000px;height=1px;preserveAspectRatio=0",
            PNG
        )),
        (4096, 1)
    );
}

#[test]
fn inline_name_size_and_type_are_accepted() {
    assert_eq!(
        size(&inline(
            "name=aW1hZ2UucG5n;size=82;type=image/png;inline=1",
            PNG
        )),
        (2, 2)
    );
}

#[test]
fn inline_argument_without_a_value_is_skipped() {
    assert_eq!(size(&inline("inline=1;stray", PNG)), (2, 2));
}

#[test]
fn inline_arguments_past_the_parameter_limit_are_read() {
    let arguments = format!("{}inline=1", "name=YQ==;".repeat(20));
    assert_eq!(size(&inline(&arguments, PNG)), (2, 2));
}

#[test]
fn file_without_inline_is_not_shown() {
    assert!(untouched(&inline("size=82", PNG)));
}

#[test]
fn file_with_inline_zero_is_not_shown() {
    assert!(untouched(&inline("inline=0", PNG)));
}

#[test]
fn inline_file_without_data_shows_nothing() {
    assert!(untouched(&fed(6, 8, &[&iterm("File=inline=1")])));
}

#[test]
fn inline_data_with_a_semicolon_shows_nothing() {
    let term = fed(
        6,
        8,
        &[&iterm(&format!("File=inline=1:{};AAAA", encoded(PNG)))],
    );
    assert!(untouched(&term));
}

#[test]
fn inline_data_outside_base64_shows_nothing() {
    assert!(untouched(&fed(6, 8, &[&iterm("File=inline=1:@@@@")])));
}

#[test]
fn inline_data_in_an_unknown_format_shows_nothing() {
    assert!(untouched(&inline("inline=1", b"plain text, not an image")));
}

#[test]
fn inline_png_with_damaged_data_shows_nothing() {
    assert!(untouched(&inline("inline=1", &PNG[..40])));
}

#[test]
fn inline_image_past_the_decoder_side_limit_shows_nothing() {
    let mut data = GIF.to_vec();
    data[6..8].copy_from_slice(&4097_u16.to_le_bytes());
    assert!(untouched(&inline("inline=1", &data)));
}

#[test]
fn other_iterm_sequences_show_nothing() {
    assert!(untouched(&fed(
        6,
        8,
        &[&iterm("SetMark"), b"\x1b]1337\x07"]
    )));
}

#[test]
fn cursor_ends_on_the_last_inline_image_row_past_its_last_column() {
    let term = inline("inline=1;width=3;height=2", PNG);
    assert_eq!(cursor(&term), (1, 3));
}

#[test]
fn inline_image_reaching_the_right_edge_moves_the_cursor_to_the_next_line() {
    let term = fed(6, 2, &[&file("inline=1;width=2", PNG)]);
    assert_eq!(cursor(&term), (1, 0));
}

#[test]
fn inline_image_at_the_bottom_scrolls_the_screen() {
    let term = fed(2, 8, &[b"x\x1b[2;1H", &file("inline=1;height=2", PNG)]);
    assert_eq!(
        (
            term.grid().absolute(0).tiles().len(),
            layout(&term),
            cursor(&term)
        ),
        (0, vec![vec![(0, 0, 40, 20)], vec![(0, 20, 40, 20)]], (1, 4))
    );
}

#[test]
fn text_written_inside_an_inline_image_splits_it() {
    let term = fed(6, 8, &[&file("inline=1;width=3", PNG), b"\x1b[1;2Hx"]);
    assert_eq!(cuts(&term, 0), [(0, 0, 10), (2, 20, 10)]);
}

#[test]
fn erasing_part_of_a_line_removes_the_inline_image_cells_in_it() {
    let term = fed(6, 8, &[&file("inline=1;width=3", PNG), b"\x1b[1;2H\x1b[K"]);
    assert_eq!(cuts(&term, 0), [(0, 0, 10)]);
}

#[test]
fn erasing_below_the_cursor_removes_inline_images() {
    let term = fed(6, 8, &[&file("inline=1;width=3", PNG), b"\x1b[1;1H\x1b[J"]);
    assert_eq!(counts(&term), [0; 6]);
}

#[test]
fn multipart_file_is_joined_before_decoding() {
    let text = encoded(PNG);
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1;size=82"),
            &iterm(&format!("FilePart={}", &text[..5])),
            &iterm(&format!("FilePart={}", &text[5..])),
            &iterm("FileEnd"),
        ],
    );
    assert_eq!(size(&term), (2, 2));
}

#[test]
fn multipart_file_keeps_its_arguments_until_the_end() {
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1;width=6px"),
            &iterm(&format!("FilePart={}", encoded(PNG))),
            &iterm("FileEnd"),
        ],
    );
    assert_eq!(size(&term), (6, 6));
}

#[test]
fn multipart_file_without_inline_is_not_shown() {
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=size=82"),
            &iterm(&format!("FilePart={}", encoded(PNG))),
            &iterm("FileEnd"),
        ],
    );
    assert!(untouched(&term));
}

#[test]
fn new_multipart_file_drops_the_parts_of_the_earlier_one() {
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1"),
            &iterm("FilePart=@@@@"),
            &iterm("MultipartFile=inline=1"),
            &iterm(&format!("FilePart={}", encoded(PNG))),
            &iterm("FileEnd"),
        ],
    );
    assert_eq!(size(&term), (2, 2));
}

#[test]
fn other_device_control_string_keeps_a_multipart_file() {
    let text = encoded(PNG);
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1"),
            &iterm(&format!("FilePart={}", &text[..8])),
            b"\x1bPp~\x1b\\",
            &iterm(&format!("FilePart={}", &text[8..])),
            &iterm("FileEnd"),
        ],
    );
    assert_eq!(size(&term), (2, 2));
}

#[test]
fn sixel_image_ends_a_multipart_file() {
    let text = encoded(PNG);
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1"),
            &iterm(&format!("FilePart={}", &text[..8])),
            &sixel("!10~"),
            &iterm(&format!("FilePart={}", &text[8..])),
            &iterm("FileEnd"),
        ],
    );
    assert_eq!(
        tiles(&term, 0)
            .iter()
            .map(|tile| tile.picture.serial)
            .collect::<Vec<u64>>(),
        [1]
    );
}

#[test]
fn file_part_without_a_multipart_file_is_ignored() {
    let term = fed(
        6,
        8,
        &[
            &iterm(&format!("FilePart={}", encoded(PNG))),
            &iterm("FileEnd"),
        ],
    );
    assert!(untouched(&term));
}

#[test]
fn file_part_with_a_semicolon_abandons_the_transfer() {
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1"),
            &iterm(&format!("FilePart={}", encoded(&trailed(84)))),
            &iterm("FilePart=AAAA;AAAA"),
            &iterm("FileEnd"),
        ],
    );
    assert!(untouched(&term));
}

#[test]
fn file_parts_past_the_string_limit_abandon_the_transfer() {
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1"),
            &iterm(&format!("FilePart={}", encoded(&trailed(9 << 20)))),
            &iterm(&format!("FilePart={}", "AAAA".repeat((1 << 20) + 1))),
            &iterm("FileEnd"),
        ],
    );
    assert!(untouched(&term));
}

#[test]
fn file_parts_within_the_string_limit_are_kept() {
    let term = fed(
        6,
        8,
        &[
            &iterm("MultipartFile=inline=1"),
            &iterm(&format!("FilePart={}", encoded(&trailed(9 << 20)))),
            &iterm(&format!("FilePart={}", "AAAA".repeat(1 << 19))),
            &iterm("FileEnd"),
        ],
    );
    assert_eq!(size(&term), (2, 2));
}

fn held(mut term: Term, input: &[u8]) -> Term {
    Parser::new().advance_until_paused(&mut term, input);
    term
}

fn completed(mut term: Term) -> Term {
    let decode = term.take_decode().unwrap();
    term.complete(decode.run());
    term
}

fn stored() -> Term {
    let mut term = fed(6, 8, &[&pixel("a=t,i=1", RED)]);
    term.take_reply();
    term
}

#[test]
fn advance_until_paused_stops_after_an_image_sequence() {
    let input = [kitty("a=T,f=100", PNG), b"x".to_vec()].concat();
    assert_eq!(
        Parser::new().advance_until_paused(&mut term(6, 8), &input),
        input.len() - 2
    );
}

#[test]
fn a_kitty_transmission_leaves_a_decode_to_take() {
    assert!(
        held(term(6, 8), &kitty("a=T,f=100", PNG))
            .take_decode()
            .is_some()
    );
}

#[test]
fn a_kitty_placement_leaves_a_decode_to_take() {
    assert!(held(stored(), &order("a=p,i=1")).take_decode().is_some());
}

#[test]
fn a_kitty_frame_leaves_a_decode_to_take() {
    assert!(
        held(stored(), &pixel("a=f,i=1", GREEN))
            .take_decode()
            .is_some()
    );
}

#[test]
fn a_sixel_image_leaves_a_decode_to_take() {
    assert!(held(term(6, 8), &sixel("!10~")).take_decode().is_some());
}

#[test]
fn an_inline_image_leaves_a_decode_to_take() {
    assert!(
        held(term(6, 8), &file("inline=1", PNG))
            .take_decode()
            .is_some()
    );
}

#[test]
fn an_image_is_not_placed_before_its_decode_completes() {
    assert_eq!(counts(&held(term(6, 8), &kitty("a=T,f=100", PNG))), [0; 6]);
}

#[test]
fn a_kitty_answer_waits_for_its_decode() {
    assert_eq!(
        reply(&mut held(term(6, 8), &kitty("a=t,f=100,i=3", PNG))),
        ""
    );
}

#[test]
fn a_completed_decode_writes_the_kitty_answer() {
    assert_eq!(
        reply(&mut completed(held(
            term(6, 8),
            &kitty("a=t,f=100,i=3", PNG)
        ))),
        answer(3, "OK")
    );
}

#[test]
fn a_completed_decode_places_the_image_as_one_parse_does() {
    let term = completed(held(term(6, 8), &kitty("a=T,f=100", PNG)));
    let whole = fed(6, 8, &[&kitty("a=T,f=100", PNG)]);
    assert_eq!(
        (layout(&term), cursor(&term)),
        (layout(&whole), cursor(&whole))
    );
}

#[test]
fn bytes_after_a_completed_decode_follow_the_image() {
    let input = [kitty("a=T,f=100", PNG), b"x".to_vec()].concat();
    let mut parser = Parser::new();
    let mut term = term(6, 8);
    let used = parser.advance_until_paused(&mut term, &input);
    let mut term = completed(term);
    parser.advance(&mut term, &input[used..]);
    let whole = fed(6, 8, &[&input]);
    assert_eq!(
        (layout(&term), cursor(&term)),
        (layout(&whole), cursor(&whole))
    );
}

#[test]
fn a_decode_keeps_the_cell_size_of_its_sequence() {
    let mut term = held(term(6, 8), &kitty("a=T,f=100", PNG));
    term.set_cell_size(5, 10);
    assert_eq!(tiles(&completed(term), 0)[0].cell, [10, 20]);
}
