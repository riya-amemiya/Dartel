#![cfg(unix)]

use std::io::{self, ErrorKind, Read, Write};

use dartel_remote::frame::{Entry, Error, Frame, LIMIT, read, write};

struct Failing;

impl Read for Failing {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::from(ErrorKind::ConnectionReset))
    }
}

#[derive(Default)]
struct Flushed {
    bytes: Vec<u8>,
    flushes: Vec<usize>,
}

impl Write for Flushed {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes.push(self.bytes.len());
        Ok(())
    }
}

fn encoded(frame: &Frame) -> Vec<u8> {
    let mut bytes = Vec::new();
    write(&mut bytes, frame).unwrap();
    bytes
}

fn raw(kind: u8, body: &[u8]) -> Vec<u8> {
    [&[kind][..], &(body.len() as u32).to_le_bytes(), body].concat()
}

fn entry(id: u64, title: &str, attached: bool, running: bool) -> Entry {
    Entry {
        id,
        title: title.to_owned(),
        attached,
        running,
    }
}

#[test]
fn every_frame_reads_back_as_itself() {
    for frame in [
        Frame::List,
        Frame::Open {
            cols: 120,
            rows: 30,
        },
        Frame::Attach {
            id: u64::MAX,
            cols: 80,
            rows: 24,
        },
        Frame::Input(b"ls -l\r\x03\x00\xFF".to_vec()),
        Frame::Input(Vec::new()),
        Frame::Resize {
            cols: u16::MAX,
            rows: 1,
        },
        Frame::Detach,
        Frame::Kill { id: 7 },
        Frame::Alive,
        Frame::Sessions(Vec::new()),
        Frame::Sessions(vec![
            entry(1, "zsh", true, false),
            entry(2, "build \u{3042}", false, true),
            entry(3, "", false, false),
        ]),
        Frame::Attached { id: 42 },
        Frame::Snapshot(b"\x1b[2J\x1b[H$ ".to_vec()),
        Frame::Output(b"\x1b[31mred\x1b[m\r\n".to_vec()),
        Frame::Exit { status: 0 },
        Frame::Exit { status: -1 },
        Frame::Error("no session has the id 9".to_owned()),
        Frame::Error(String::new()),
    ] {
        assert_eq!(read(encoded(&frame).as_slice()).unwrap(), frame);
    }
}

#[test]
fn header_is_the_kind_and_the_little_endian_length_of_the_body() {
    assert_eq!(
        encoded(&Frame::Attach {
            id: 0x0102_0304_0506_0708,
            cols: 0x0A0B,
            rows: 0x0C0D,
        }),
        [
            0x03, 12, 0, 0, 0, 8, 7, 6, 5, 4, 3, 2, 1, 0x0B, 0x0A, 0x0D, 0x0C
        ]
    );
}

#[test]
fn sessions_count_the_entries_and_prefix_each_title_with_its_length() {
    assert_eq!(
        encoded(&Frame::Sessions(vec![entry(5, "sh", true, false)])),
        [
            0x81, 20, 0, 0, 0, 1, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, b's', b'h', 1, 0
        ]
    );
}

#[test]
fn exit_status_is_a_little_endian_signed_integer() {
    assert_eq!(
        encoded(&Frame::Exit { status: -2 }),
        [0x85, 4, 0, 0, 0, 0xFE, 0xFF, 0xFF, 0xFF]
    );
}

#[test]
fn alive_is_kind_eight_with_an_empty_body() {
    assert_eq!(encoded(&Frame::Alive), [0x08, 0, 0, 0, 0]);
}

#[test]
fn alive_with_a_body_is_refused() {
    assert!(matches!(
        read(raw(0x08, &[0]).as_slice()),
        Err(Error::Body(0x08))
    ));
}

#[test]
fn bytes_and_messages_fill_the_body_without_a_second_length() {
    assert_eq!(
        encoded(&Frame::Output(b"ab".to_vec())),
        [0x84, 2, 0, 0, 0, b'a', b'b']
    );
    assert_eq!(
        encoded(&Frame::Error("no".to_owned())),
        [0x86, 2, 0, 0, 0, b'n', b'o']
    );
}

#[test]
fn write_flushes_once_after_the_whole_frame() {
    let mut writer = Flushed::default();
    write(&mut writer, &Frame::Output(b"ab".to_vec())).unwrap();
    assert_eq!(writer.flushes, [7]);
}

#[test]
fn frames_read_one_after_another_from_one_stream() {
    let bytes = [encoded(&Frame::List), encoded(&Frame::Input(b"x".to_vec()))].concat();
    let mut stream = bytes.as_slice();
    assert_eq!(read(&mut stream).unwrap(), Frame::List);
    assert_eq!(read(&mut stream).unwrap(), Frame::Input(b"x".to_vec()));
    assert!(matches!(read(&mut stream), Err(Error::Closed)));
}

#[test]
fn stream_that_ends_before_a_frame_is_closed() {
    assert!(matches!(read([].as_slice()), Err(Error::Closed)));
}

#[test]
fn stream_that_ends_inside_the_header_is_truncated() {
    assert!(matches!(
        read([0x01, 0, 0].as_slice()),
        Err(Error::Truncated)
    ));
}

#[test]
fn stream_that_ends_inside_the_body_is_truncated() {
    let bytes = encoded(&Frame::Input(b"hello".to_vec()));
    assert!(matches!(
        read(&bytes[..bytes.len() - 1]),
        Err(Error::Truncated)
    ));
}

#[test]
fn unknown_kind_is_refused_with_its_byte() {
    assert!(matches!(
        read(raw(0x09, b"").as_slice()),
        Err(Error::Kind(0x09))
    ));
    assert!(matches!(
        read(raw(0x00, b"").as_slice()),
        Err(Error::Kind(0x00))
    ));
}

#[test]
fn body_longer_than_the_limit_is_refused_before_it_is_read() {
    let header = [&[0x04][..], &(LIMIT + 1).to_le_bytes()].concat();
    assert!(matches!(
        read(header.as_slice()),
        Err(Error::Oversized(length)) if length == LIMIT as usize + 1
    ));
}

#[test]
fn body_of_the_limit_is_read() {
    let frame = Frame::Output(vec![b'x'; LIMIT as usize]);
    assert_eq!(read(encoded(&frame).as_slice()).unwrap(), frame);
}

#[test]
fn body_longer_than_the_limit_is_not_written() {
    let mut bytes = Vec::new();
    assert!(matches!(
        write(&mut bytes, &Frame::Input(vec![0; LIMIT as usize + 1])),
        Err(Error::Oversized(length)) if length == LIMIT as usize + 1
    ));
    assert_eq!(bytes, Vec::<u8>::new());
}

#[test]
fn error_message_that_is_not_utf8_is_refused() {
    assert!(matches!(
        read(raw(0x86, b"\xFF").as_slice()),
        Err(Error::Text)
    ));
}

#[test]
fn session_title_that_is_not_utf8_is_refused() {
    let body = [
        &1u32.to_le_bytes()[..],
        &5u64.to_le_bytes(),
        &1u32.to_le_bytes(),
        b"\xC3",
        &[0, 0],
    ]
    .concat();
    assert!(matches!(
        read(raw(0x81, &body).as_slice()),
        Err(Error::Text)
    ));
}

#[test]
fn body_shorter_than_its_fields_is_refused() {
    assert!(matches!(
        read(raw(0x02, &[80, 0, 24]).as_slice()),
        Err(Error::Body(0x02))
    ));
}

#[test]
fn body_longer_than_its_fields_is_refused() {
    assert!(matches!(
        read(raw(0x06, &[0]).as_slice()),
        Err(Error::Body(0x06))
    ));
    assert!(matches!(
        read(raw(0x82, &[1, 0, 0, 0, 0, 0, 0, 0, 0]).as_slice()),
        Err(Error::Body(0x82))
    ));
}

#[test]
fn title_length_past_the_body_is_refused() {
    let body = [
        &1u32.to_le_bytes()[..],
        &5u64.to_le_bytes(),
        &u32::MAX.to_le_bytes(),
        b"sh",
    ]
    .concat();
    assert!(matches!(
        read(raw(0x81, &body).as_slice()),
        Err(Error::Body(0x81))
    ));
}

#[test]
fn session_count_past_the_body_is_refused() {
    assert!(matches!(
        read(raw(0x81, &u32::MAX.to_le_bytes()).as_slice()),
        Err(Error::Body(0x81))
    ));
}

#[test]
fn flag_other_than_zero_or_one_is_refused() {
    let body = [
        &1u32.to_le_bytes()[..],
        &5u64.to_le_bytes(),
        &0u32.to_le_bytes(),
        &[2, 0],
    ]
    .concat();
    assert!(matches!(
        read(raw(0x81, &body).as_slice()),
        Err(Error::Body(0x81))
    ));
}

#[test]
fn failure_of_the_stream_passes_through() {
    assert!(matches!(
        read(Failing),
        Err(Error::Io(error)) if error.kind() == ErrorKind::ConnectionReset
    ));
}
