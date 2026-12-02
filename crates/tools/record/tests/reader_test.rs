#![cfg(unix)]

use std::time::Duration;

use dartel_record::{Cast, Error, Event, Header, Kind, Recording, read};

const HEADER: &str = "{\"version\": 2, \"width\": 80, \"height\": 24}";

fn with(lines: &[&str]) -> Vec<u8> {
    format!("{HEADER}\n{}\n", lines.join("\n")).into_bytes()
}

fn events(lines: &[&str]) -> Vec<Event> {
    read(&with(lines)).unwrap().events
}

fn refusal(bytes: &[u8]) -> (usize, &'static str) {
    match read(bytes) {
        Err(Error::Damaged { line, reason }) => (line, reason),
        other => panic!("not refused: {other:?}"),
    }
}

fn header_refusal(header: &str) -> (usize, &'static str) {
    refusal(format!("{header}\n").as_bytes())
}

fn event_refusal(event: &str) -> (usize, &'static str) {
    refusal(&with(&["[0.5, \"o\", \"a\"]", event]))
}

#[test]
fn minimal_header_gives_the_size_and_no_event() {
    assert_eq!(
        read(format!("{HEADER}\n").as_bytes()).unwrap(),
        Recording {
            width: 80,
            height: 24,
            events: Vec::new(),
        }
    );
}

#[test]
fn header_with_every_optional_key_of_the_specification_is_read() {
    let header = "{\"version\": 2, \"width\": 80, \"height\": 24, \"timestamp\": 1504467315, \
                  \"duration\": 123.45, \"command\": \"/bin/bash\", \"title\": \"Demo\", \
                  \"idle_time_limit\": 2, \"env\": {\"SHELL\": \"/bin/bash\", \"TERM\": \"xterm-256color\"}, \
                  \"theme\": {\"fg\": \"#d0d0d0\", \"bg\": \"#212121\", \"palette\": \"#151515:#ac4142\"}}";
    assert_eq!(read(header.as_bytes()).unwrap().width, 80);
}

#[test]
fn file_without_a_final_newline_is_read() {
    assert_eq!(
        read(format!("{HEADER}\n[1.0, \"o\", \"a\"]").as_bytes())
            .unwrap()
            .events
            .len(),
        1
    );
}

#[test]
fn lines_ending_in_carriage_returns_are_read() {
    assert_eq!(
        read(format!("{HEADER}\r\n[1.0, \"o\", \"a\"]\r\n").as_bytes())
            .unwrap()
            .events
            .len(),
        1
    );
}

#[test]
fn output_event_is_read() {
    assert_eq!(
        events(&["[0.248848, \"o\", \"\\u001b[1;31mHello\\n\"]"]),
        [Event {
            time: Duration::from_secs_f64(0.248_848),
            kind: Kind::Output("\u{1b}[1;31mHello\n".into()),
        }]
    );
}

#[test]
fn input_event_is_read() {
    assert_eq!(
        events(&["[5.0, \"i\", \"h\"]"])[0].kind,
        Kind::Input("h".into())
    );
}

#[test]
fn marker_event_is_read() {
    assert_eq!(
        events(&["[10.0, \"m\", \"Configuration\"]"])[0].kind,
        Kind::Marker("Configuration".into())
    );
}

#[test]
fn resize_event_is_read() {
    assert_eq!(
        events(&["[5.0, \"r\", \"100x50\"]"])[0].kind,
        Kind::Resize {
            cols: 100,
            lines: 50
        }
    );
}

#[test]
fn events_with_the_same_time_are_read() {
    assert_eq!(
        events(&["[1.0, \"o\", \"a\"]", "[1.0, \"o\", \"b\"]"]).len(),
        2
    );
}

#[test]
fn every_character_written_by_a_cast_reads_back_as_itself() {
    let text: String = (0..=0x2ff_u32)
        .filter_map(char::from_u32)
        .chain(['\u{3042}', '\u{1f600}'])
        .collect();
    let mut cast = Cast::new(
        Vec::new(),
        &Header {
            width: 80,
            height: 24,
            timestamp: 0,
            env: Vec::new(),
        },
    )
    .unwrap();
    cast.output(Duration::from_secs(1), text.as_bytes())
        .unwrap();
    let bytes = cast.finish(Duration::from_secs(1)).unwrap();
    assert_eq!(read(&bytes).unwrap().events[0].kind, Kind::Output(text));
}

#[test]
fn empty_file_is_refused_on_the_first_line() {
    assert_eq!(refusal(b""), (1, "the line is not valid JSON"));
}

#[test]
fn line_that_is_not_utf8_is_refused_with_its_number() {
    assert_eq!(
        refusal(
            &[
                with(&["[1.0, \"o\", \"a\"]"]),
                b"[2.0, \"o\", \"\xff\"]\n".to_vec()
            ]
            .concat()
        ),
        (3, "the line is not UTF-8")
    );
}

#[test]
fn line_that_is_not_json_is_refused_with_its_number() {
    assert_eq!(
        refusal(&with(&["[1.0, \"o\", \"a\"]", "[2.0, \"o\""])),
        (3, "the line is not valid JSON")
    );
}

#[test]
fn blank_line_between_events_is_refused() {
    assert_eq!(
        refusal(&with(&["[1.0, \"o\", \"a\"]", "", "[2.0, \"o\", \"b\"]"])),
        (3, "the line is not valid JSON")
    );
}

#[test]
fn header_that_is_not_an_object_is_refused() {
    assert_eq!(
        header_refusal("[2, 80, 24]"),
        (1, "the header is not an object")
    );
}

#[test]
fn header_of_another_version_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 1, \"width\": 80, \"height\": 24}"),
        (1, "the header does not name version 2")
    );
}

#[test]
fn header_without_a_version_is_refused() {
    assert_eq!(
        header_refusal("{\"width\": 80, \"height\": 24}"),
        (1, "the header does not name version 2")
    );
}

#[test]
fn header_with_an_unknown_key_is_read() {
    assert_eq!(
        read(b"{\"version\": 2, \"width\": 80, \"height\": 24, \"x\": [true, null]}")
            .unwrap()
            .height,
        24
    );
}

#[test]
fn header_without_a_width_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 2, \"height\": 24}"),
        (1, "the width is not a number of columns")
    );
}

#[test]
fn width_that_is_a_string_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 2, \"width\": \"80\", \"height\": 24}"),
        (1, "the width is not a number of columns")
    );
}

#[test]
fn width_with_a_fraction_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 2, \"width\": 80.5, \"height\": 24}"),
        (1, "the width is not a number of columns")
    );
}

#[test]
fn negative_width_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 2, \"width\": -1, \"height\": 24}"),
        (1, "the width is not a number of columns")
    );
}

#[test]
fn width_past_the_largest_terminal_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 2, \"width\": 65536, \"height\": 24}"),
        (1, "the width is not a number of columns")
    );
}

#[test]
fn largest_width_is_read() {
    assert_eq!(
        read(b"{\"version\": 2, \"width\": 65535, \"height\": 24}")
            .unwrap()
            .width,
        u16::MAX
    );
}

#[test]
fn header_without_a_height_is_refused() {
    assert_eq!(
        header_refusal("{\"version\": 2, \"width\": 80}"),
        (1, "the height is not a number of lines")
    );
}

#[test]
fn event_that_is_not_an_array_is_refused() {
    assert_eq!(
        event_refusal("{\"time\": 1.0}"),
        (3, "the event is not an array")
    );
}

#[test]
fn event_of_two_elements_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"o\"]"),
        (3, "the event does not hold three elements")
    );
}

#[test]
fn event_of_four_elements_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"o\", \"a\", \"b\"]"),
        (3, "the event does not hold three elements")
    );
}

#[test]
fn time_that_is_a_string_is_refused() {
    assert_eq!(
        event_refusal("[\"1.0\", \"o\", \"a\"]"),
        (3, "the time is not a number of seconds")
    );
}

#[test]
fn negative_time_is_refused() {
    assert_eq!(
        event_refusal("[-1.0, \"o\", \"a\"]"),
        (3, "the time is not a number of seconds")
    );
}

#[test]
fn time_before_the_previous_event_is_refused() {
    assert_eq!(
        event_refusal("[0.25, \"o\", \"a\"]"),
        (3, "the time is earlier than the time of the line before")
    );
}

#[test]
fn event_code_that_is_not_a_string_is_refused() {
    assert_eq!(
        event_refusal("[1.0, 111, \"a\"]"),
        (3, "the event code is not a string")
    );
}

#[test]
fn event_data_that_is_not_a_string_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"o\", 5]"),
        (3, "the event data is not a string")
    );
}

#[test]
fn event_with_an_unknown_code_is_skipped() {
    assert_eq!(
        events(&["[1.0, \"x\", \"a\"]", "[2.0, \"o\", \"b\"]"]),
        [Event {
            time: Duration::from_secs(2),
            kind: Kind::Output("b".into()),
        }]
    );
}

#[test]
fn event_with_an_unknown_code_and_data_that_is_not_a_string_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"x\", {}]"),
        (3, "the event data is not a string")
    );
}

#[test]
fn time_of_a_skipped_event_is_the_time_the_next_line_is_checked_against() {
    assert_eq!(
        refusal(&with(&["[2.0, \"x\", \"a\"]", "[1.0, \"o\", \"b\"]"])),
        (3, "the time is earlier than the time of the line before")
    );
}

#[test]
fn time_of_an_unknown_event_before_the_previous_line_is_refused() {
    assert_eq!(
        event_refusal("[0.25, \"x\", \"a\"]"),
        (3, "the time is earlier than the time of the line before")
    );
}

#[test]
fn size_without_an_x_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"r\", \"100\"]"),
        (3, "the size is not COLSxROWS")
    );
}

#[test]
fn size_without_columns_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"r\", \"x50\"]"),
        (3, "the size is not COLSxROWS")
    );
}

#[test]
fn size_with_a_sign_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"r\", \"100x+50\"]"),
        (3, "the size is not COLSxROWS")
    );
}

#[test]
fn size_past_the_largest_terminal_is_refused() {
    assert_eq!(
        event_refusal("[1.0, \"r\", \"65536x50\"]"),
        (3, "the size is not COLSxROWS")
    );
}
