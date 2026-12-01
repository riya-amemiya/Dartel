#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use dartel_control::{Opening, Reply, Request};

fn opening(directory: Option<&str>, near: Option<u64>, input: &[u8]) -> Request {
    Request::Open(Opening {
        directory: directory.map(PathBuf::from),
        near,
        input: input.to_vec(),
    })
}

#[test]
fn every_request_decodes_to_itself() {
    for request in [
        Request::List,
        Request::Read { id: 3, lines: None },
        Request::Read {
            id: 3,
            lines: Some(40),
        },
        Request::Output { id: 7 },
        Request::Send {
            id: 1,
            text: b"ls -l\r".to_vec(),
        },
        opening(None, None, b""),
        opening(Some("/tmp/a b"), Some(2), b"echo hello\r"),
        Request::Wait {
            id: 4,
            timeout: None,
        },
        Request::Wait {
            id: 4,
            timeout: Some(Duration::from_millis(1500)),
        },
    ] {
        assert_eq!(Request::decode(&request.encode()), Some(request));
    }
}

#[test]
fn request_fields_are_separated_by_nul_bytes() {
    assert_eq!(
        Request::Send {
            id: 12,
            text: b"a b".to_vec()
        }
        .encode(),
        b"send\x0012\x00a b"
    );
}

#[test]
fn sent_text_keeps_newlines_spaces_and_control_characters() {
    let text = "line one\nline two\r\t\x03 \u{3042}\x1b[A"
        .as_bytes()
        .to_vec();
    assert_eq!(
        Request::decode(
            &Request::Send {
                id: 1,
                text: text.clone()
            }
            .encode()
        ),
        Some(Request::Send { id: 1, text })
    );
}

#[test]
fn opening_keeps_a_directory_that_is_not_utf8() {
    let directory = PathBuf::from(OsStr::from_bytes(b"/tmp/\xFF"));
    let request = Request::Open(Opening {
        directory: Some(directory),
        near: None,
        input: Vec::new(),
    });
    assert_eq!(Request::decode(&request.encode()), Some(request));
}

#[test]
fn longest_timeout_is_kept_as_the_most_milliseconds() {
    assert_eq!(
        Request::decode(
            &Request::Wait {
                id: 1,
                timeout: Some(Duration::MAX)
            }
            .encode()
        ),
        Some(Request::Wait {
            id: 1,
            timeout: Some(Duration::from_millis(u64::MAX))
        })
    );
}

#[test]
fn unknown_request_is_malformed() {
    assert_eq!(Request::decode(b"quit"), None);
    assert_eq!(Request::decode(b""), None);
}

#[test]
fn request_with_a_wrong_field_count_is_malformed() {
    for bytes in [
        b"list\x00".as_slice(),
        b"read\x003",
        b"output\x003\x00",
        b"send\x001",
        b"open\x00\x00",
        b"wait\x001\x00\x00",
    ] {
        assert_eq!(Request::decode(bytes), None);
    }
}

#[test]
fn request_with_a_field_that_is_not_a_number_is_malformed() {
    for bytes in [
        b"read\x00x\x00".as_slice(),
        b"read\x001\x00-2",
        b"output\x00",
        b"send\x00\xFF\x00a",
        b"open\x00\x00one\x00",
        b"wait\x001\x001.5",
    ] {
        assert_eq!(Request::decode(bytes), None);
    }
}

#[test]
fn every_reply_decodes_to_itself() {
    for reply in [
        Reply::Success(Vec::new()),
        Reply::Success(b"one\ntwo\n\x00three".to_vec()),
        Reply::Timeout(Vec::new()),
        Reply::Failure("no tab has the id 9".to_owned()),
    ] {
        assert_eq!(Reply::decode(&reply.encode()), Some(reply));
    }
}

#[test]
fn reply_starts_with_its_status_line() {
    assert_eq!(Reply::Success(b"3\n".to_vec()).encode(), b"ok\n3\n");
    assert_eq!(Reply::Timeout(Vec::new()).encode(), b"timeout\n");
    assert_eq!(
        Reply::Failure("tab 2 is closed".to_owned()).encode(),
        b"error tab 2 is closed\n"
    );
}

#[test]
fn failure_message_stays_on_one_line() {
    assert_eq!(
        Reply::Failure("one\ntwo".to_owned()).encode(),
        b"error one two\n"
    );
}

#[test]
fn reply_without_a_status_line_is_malformed() {
    for bytes in [b"".as_slice(), b"ok", b"done\n", b"error\n", b"OK\npayload"] {
        assert_eq!(Reply::decode(bytes), None);
    }
}
