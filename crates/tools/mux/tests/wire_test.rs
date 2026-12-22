#![cfg(unix)]

use std::io::{Cursor, ErrorKind};
use std::path::PathBuf;

use dartel_mux::wire::{self, Ending, LIMIT, Message, Take};

fn messages() -> Vec<Message> {
    vec![
        Message::New {
            cols: 80,
            rows: 24,
            name: "work".to_owned(),
            directory: PathBuf::from("/tmp/a b"),
        },
        Message::New {
            cols: 1,
            rows: 2,
            name: String::new(),
            directory: PathBuf::new(),
        },
        Message::Attach {
            cols: 120,
            rows: 40,
            name: "caf\u{e9}".to_owned(),
        },
        Message::Attach {
            cols: 0,
            rows: 0,
            name: String::new(),
        },
        Message::List,
        Message::Kill {
            name: "work".to_owned(),
        },
        Message::Input(b"ls\r".to_vec()),
        Message::Input(Vec::new()),
        Message::Resize {
            cols: 300,
            rows: 100,
        },
        Message::Output(b"\x1b[1;1Hhello".to_vec()),
        Message::End {
            ending: Ending::Detached,
            text: "detached from session work".to_owned(),
        },
        Message::End {
            ending: Ending::Exited,
            text: String::new(),
        },
        Message::End {
            ending: Ending::Refused,
            text: "no session runs".to_owned(),
        },
        Message::End {
            ending: Ending::Answered,
            text: "work: 1 window\n".to_owned(),
        },
        Message::Open {
            cols: 80,
            rows: 24,
            name: "work".to_owned(),
            directory: PathBuf::from("/tmp/a b"),
            input: b"make test\r".to_vec(),
        },
        Message::Open {
            cols: 80,
            rows: 24,
            name: String::new(),
            directory: PathBuf::new(),
            input: Vec::new(),
        },
        Message::Read {
            name: "work".to_owned(),
            take: Take::Screen,
        },
        Message::Read {
            name: "work".to_owned(),
            take: Take::Lines(0x0102_0304),
        },
        Message::Read {
            name: String::new(),
            take: Take::Output,
        },
        Message::Send {
            name: "caf\u{e9}".to_owned(),
            bytes: vec![0x03, 0xff],
        },
        Message::Send {
            name: "work".to_owned(),
            bytes: Vec::new(),
        },
        Message::Wait {
            name: "work".to_owned(),
            timeout: None,
        },
        Message::Wait {
            name: "work".to_owned(),
            timeout: Some(0),
        },
        Message::Wait {
            name: "work".to_owned(),
            timeout: Some(u64::MAX),
        },
        Message::Expired,
    ]
}

fn refused(bytes: &[u8]) -> ErrorKind {
    wire::read(Cursor::new(bytes)).unwrap_err().kind()
}

#[test]
fn every_message_reads_back_as_it_was_encoded() {
    for message in messages() {
        let bytes = wire::encode(&message);
        assert_eq!(wire::read(Cursor::new(bytes)).unwrap(), message);
    }
}

#[test]
fn encode_writes_the_kind_the_length_and_the_payload() {
    let bytes = wire::encode(&Message::Resize {
        cols: 0x0102,
        rows: 0x0304,
    });
    assert_eq!(bytes, [6, 0, 0, 0, 4, 1, 2, 3, 4]);
}

#[test]
fn encode_writes_the_name_length_of_a_new_session() {
    let bytes = wire::encode(&Message::New {
        cols: 80,
        rows: 24,
        name: "ab".to_owned(),
        directory: PathBuf::from("/x"),
    });
    assert_eq!(
        bytes,
        [1, 0, 0, 0, 10, 0, 80, 0, 24, 0, 2, b'a', b'b', b'/', b'x']
    );
}

#[test]
fn write_sends_the_bytes_of_encode() {
    let message = Message::Input(b"echo".to_vec());
    let mut out = Vec::new();
    wire::write(&mut out, &message).unwrap();
    assert_eq!(out, wire::encode(&message));
}

#[test]
fn read_takes_one_message_at_a_time() {
    let mut bytes = wire::encode(&Message::List);
    bytes.extend(wire::encode(&Message::Input(b"a".to_vec())));
    let mut reader = Cursor::new(bytes);
    assert_eq!(wire::read(&mut reader).unwrap(), Message::List);
    assert_eq!(
        wire::read(&mut reader).unwrap(),
        Message::Input(b"a".to_vec())
    );
    assert_eq!(
        wire::read(&mut reader).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}

#[test]
fn read_refuses_a_length_over_the_limit() {
    let mut bytes = vec![5];
    bytes.extend((LIMIT + 1).to_be_bytes());
    assert_eq!(refused(&bytes), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_a_kind_it_does_not_know() {
    assert_eq!(refused(&[0, 0, 0, 0, 0]), ErrorKind::InvalidData);
    assert_eq!(refused(&[9, 0, 0, 0, 0]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_an_unknown_ending() {
    assert_eq!(refused(&[8, 0, 0, 0, 1, 4]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_an_end_without_an_ending() {
    assert_eq!(refused(&[8, 0, 0, 0, 0]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_a_name_that_is_not_utf8() {
    assert_eq!(refused(&[4, 0, 0, 0, 1, 0xff]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_a_resize_shorter_than_its_size() {
    assert_eq!(refused(&[6, 0, 0, 0, 3, 0, 80, 0]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_a_new_session_without_a_name_length() {
    assert_eq!(
        refused(&[1, 0, 0, 0, 5, 0, 80, 0, 24, 0]),
        ErrorKind::InvalidData
    );
}

#[test]
fn read_refuses_a_name_longer_than_its_message() {
    assert_eq!(
        refused(&[1, 0, 0, 0, 7, 0, 80, 0, 24, 0, 9, b'a']),
        ErrorKind::InvalidData
    );
}

#[test]
fn encode_writes_the_length_of_the_name_before_the_text_to_send() {
    let bytes = wire::encode(&Message::Send {
        name: "ab".to_owned(),
        bytes: b"ls".to_vec(),
    });
    assert_eq!(bytes, [11, 0, 0, 0, 8, 0, 0, 0, 2, b'a', b'b', b'l', b's']);
}

#[test]
fn read_refuses_a_send_without_a_name_length() {
    assert_eq!(refused(&[11, 0, 0, 0, 3, 0, 0, 0]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_a_part_longer_than_its_message() {
    assert_eq!(
        refused(&[11, 0, 0, 0, 5, 0, 0, 0, 9, b'a']),
        ErrorKind::InvalidData
    );
}

#[test]
fn read_refuses_a_request_for_an_unknown_text() {
    assert_eq!(
        refused(&[10, 0, 0, 0, 6, 3, 0, 0, 0, 0, b'a']),
        ErrorKind::InvalidData
    );
}

#[test]
fn read_refuses_a_request_for_text_without_a_line_count() {
    assert_eq!(refused(&[10, 0, 0, 0, 2, 1, 0]), ErrorKind::InvalidData);
}

#[test]
fn read_refuses_a_wait_without_a_timeout() {
    assert_eq!(refused(&[12, 0, 0, 0, 2, 0, 0]), ErrorKind::InvalidData);
}

#[test]
fn read_reports_a_message_cut_short() {
    assert_eq!(refused(&[5, 0, 0, 0, 3, b'a']), ErrorKind::UnexpectedEof);
    assert_eq!(refused(&[5, 0, 0]), ErrorKind::UnexpectedEof);
}
