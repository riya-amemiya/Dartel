#![cfg(unix)]

use std::io::{self, Write};
use std::time::Duration;

use dartel_record::{Cast, Header, decode, event_line, header_line, quote, seconds};

struct Full(usize);

impl Write for Full {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0 < bytes.len() {
            return Err(io::Error::other("full"));
        }
        self.0 -= bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn header() -> Header {
    Header {
        width: 80,
        height: 24,
        timestamp: 1_504_467_315,
        env: vec![
            ("SHELL".into(), "/bin/zsh".into()),
            ("TERM".into(), "xterm-256color".into()),
        ],
    }
}

fn written(cast: Cast<Vec<u8>>, time: Duration) -> String {
    String::from_utf8(cast.finish(time).unwrap()).unwrap()
}

fn body(cast: Cast<Vec<u8>>) -> String {
    let text = written(cast, Duration::from_secs(9));
    text[header_line(&header()).len()..].to_owned()
}

#[test]
fn printable_ascii_is_quoted_as_it_is() {
    assert_eq!(quote("Hello, World! ~"), "\"Hello, World! ~\"");
}

#[test]
fn quote_is_escaped() {
    assert_eq!(quote("\""), r#""\"""#);
}

#[test]
fn backslash_is_escaped() {
    assert_eq!(quote("\\"), r#""\\""#);
}

#[test]
fn newline_takes_its_short_escape() {
    assert_eq!(quote("\n"), r#""\n""#);
}

#[test]
fn carriage_return_takes_its_short_escape() {
    assert_eq!(quote("\r"), r#""\r""#);
}

#[test]
fn tab_takes_its_short_escape() {
    assert_eq!(quote("\t"), r#""\t""#);
}

#[test]
fn backspace_takes_its_short_escape() {
    assert_eq!(quote("\u{8}"), r#""\b""#);
}

#[test]
fn form_feed_takes_its_short_escape() {
    assert_eq!(quote("\u{c}"), r#""\f""#);
}

#[test]
fn escape_character_is_written_as_a_unicode_escape() {
    assert_eq!(quote("\u{1b}[0m"), r#""\u001b[0m""#);
}

#[test]
fn nul_is_written_as_a_unicode_escape() {
    assert_eq!(quote("\0"), r#""\u0000""#);
}

#[test]
fn last_c0_control_is_written_as_a_unicode_escape() {
    assert_eq!(quote("\u{1f}"), r#""\u001f""#);
}

#[test]
fn delete_is_written_as_a_unicode_escape() {
    assert_eq!(quote("\u{7f}"), r#""\u007f""#);
}

#[test]
fn c1_control_is_written_as_a_unicode_escape() {
    assert_eq!(quote("\u{9b}"), r#""\u009b""#);
}

#[test]
fn character_after_the_c1_controls_is_quoted_as_it_is() {
    assert_eq!(quote("\u{a0}"), "\"\u{a0}\"");
}

#[test]
fn non_ascii_text_is_quoted_as_it_is() {
    assert_eq!(quote("\u{3042}\u{1f600}"), "\"\u{3042}\u{1f600}\"");
}

#[test]
fn valid_utf8_is_decoded_whole() {
    assert_eq!(
        decode("a\u{3042}".as_bytes()),
        ("a\u{3042}".to_owned(), &[][..])
    );
}

#[test]
fn invalid_byte_becomes_a_replacement_character() {
    assert_eq!(decode(b"a\xffb"), ("a\u{fffd}b".to_owned(), &[][..]));
}

#[test]
fn incomplete_sequence_at_the_end_is_held_back() {
    assert_eq!(decode(b"a\xe3\x81"), ("a".to_owned(), &b"\xe3\x81"[..]));
}

#[test]
fn incomplete_sequence_before_other_bytes_becomes_a_replacement_character() {
    assert_eq!(decode(b"\xe3\x81a"), ("\u{fffd}a".to_owned(), &[][..]));
}

#[test]
fn whole_seconds_take_six_decimals() {
    assert_eq!(seconds(Duration::from_secs(5)), "5.000000");
}

#[test]
fn seconds_keep_microseconds() {
    assert_eq!(seconds(Duration::from_micros(1_001_376)), "1.001376");
}

#[test]
fn seconds_drop_the_part_below_a_microsecond() {
    assert_eq!(seconds(Duration::from_nanos(248_848_999)), "0.248848");
}

#[test]
fn header_line_holds_the_version_the_size_the_timestamp_and_the_environment() {
    assert_eq!(
        header_line(&header()),
        "{\"version\": 2, \"width\": 80, \"height\": 24, \"timestamp\": 1504467315, \
         \"env\": {\"SHELL\": \"/bin/zsh\", \"TERM\": \"xterm-256color\"}}\n"
    );
}

#[test]
fn header_line_without_variables_holds_an_empty_environment() {
    let header = Header {
        env: Vec::new(),
        ..header()
    };
    assert!(header_line(&header).ends_with("\"env\": {}}\n"));
}

#[test]
fn output_event_line_holds_the_time_the_code_and_the_quoted_data() {
    assert_eq!(
        event_line(Duration::from_micros(248_848), 'o', "hi\r\n"),
        "[0.248848, \"o\", \"hi\\r\\n\"]\n"
    );
}

#[test]
fn new_cast_writes_the_header_line() {
    let cast = Cast::new(Vec::new(), &header()).unwrap();
    assert_eq!(written(cast, Duration::ZERO), header_line(&header()));
}

#[test]
fn header_that_cannot_be_written_is_an_error() {
    assert!(Cast::new(Full(10), &header()).is_err());
}

#[test]
fn output_writes_one_event() {
    let mut cast = Cast::new(Vec::new(), &header()).unwrap();
    cast.output(Duration::from_millis(1500), b"hello").unwrap();
    assert_eq!(body(cast), "[1.500000, \"o\", \"hello\"]\n");
}

#[test]
fn output_split_inside_a_character_is_joined_in_the_next_event() {
    let mut cast = Cast::new(Vec::new(), &header()).unwrap();
    cast.output(Duration::from_secs(1), b"a\xe3\x81").unwrap();
    cast.output(Duration::from_secs(2), b"\x82b").unwrap();
    assert_eq!(
        body(cast),
        "[1.000000, \"o\", \"a\"]\n[2.000000, \"o\", \"\u{3042}b\"]\n"
    );
}

#[test]
fn output_of_only_part_of_a_character_writes_no_event() {
    let mut cast = Cast::new(Vec::new(), &header()).unwrap();
    cast.output(Duration::from_secs(1), b"\xe3").unwrap();
    cast.output(Duration::from_secs(2), b"\x81\x82").unwrap();
    assert_eq!(body(cast), "[2.000000, \"o\", \"\u{3042}\"]\n");
}

#[test]
fn output_that_cannot_be_written_is_an_error() {
    let mut cast = Cast::new(Full(header_line(&header()).len()), &header()).unwrap();
    assert!(cast.output(Duration::ZERO, b"x").is_err());
}

#[test]
fn resize_writes_columns_by_lines() {
    let mut cast = Cast::new(Vec::new(), &header()).unwrap();
    cast.resize(Duration::from_secs(4), 100, 50).unwrap();
    assert_eq!(body(cast), "[4.000000, \"r\", \"100x50\"]\n");
}

#[test]
fn finish_writes_a_replacement_character_for_a_held_back_sequence() {
    let mut cast = Cast::new(Vec::new(), &header()).unwrap();
    cast.output(Duration::from_secs(1), b"\xe3\x81").unwrap();
    assert_eq!(body(cast), "[9.000000, \"o\", \"\u{fffd}\"]\n");
}

#[test]
fn finish_without_a_held_back_sequence_writes_nothing() {
    let mut cast = Cast::new(Vec::new(), &header()).unwrap();
    cast.output(Duration::from_secs(1), b"ok").unwrap();
    assert_eq!(body(cast), "[1.000000, \"o\", \"ok\"]\n");
}

#[test]
fn finish_that_cannot_write_the_held_back_sequence_is_an_error() {
    let mut cast = Cast::new(Full(header_line(&header()).len()), &header()).unwrap();
    cast.output(Duration::ZERO, b"\xe3").unwrap();
    assert!(cast.finish(Duration::ZERO).is_err());
}
