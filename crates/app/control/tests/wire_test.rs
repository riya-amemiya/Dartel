#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use dartel_control::{
    Connecting, Opening, Outcome, Reach, Reply, Report, Request, Running, Splitting, Until,
};

fn opening(directory: Option<&str>, near: Option<u64>, input: &[u8]) -> Request {
    Request::Open(Opening {
        directory: directory.map(PathBuf::from),
        near,
        background: false,
        input: input.to_vec(),
    })
}

fn background(directory: Option<&str>, near: Option<u64>, input: &[u8]) -> Request {
    Request::Open(Opening {
        directory: directory.map(PathBuf::from),
        near,
        background: true,
        input: input.to_vec(),
    })
}

fn splitting(below: bool, background: bool, directory: Option<&str>, input: &[u8]) -> Request {
    Request::Split(Splitting {
        id: 7,
        below,
        background,
        directory: directory.map(PathBuf::from),
        input: input.to_vec(),
    })
}

fn connecting(host: &str, port: Option<u16>, near: Option<u64>) -> Request {
    Request::Connect(Connecting {
        host: host.to_owned(),
        port,
        near,
    })
}

fn keys(names: &[&str]) -> Request {
    Request::Keys {
        id: 5,
        keys: names.iter().map(|name| name.parse().unwrap()).collect(),
    }
}

fn paste(text: &str, enter: bool) -> Request {
    Request::Paste {
        id: 5,
        text: text.to_owned(),
        enter,
    }
}

fn waiting(timeout: Option<Duration>, until: Until) -> Request {
    Request::Wait {
        id: 4,
        timeout,
        until,
    }
}

fn running(command: &[u8], timeout: Option<Duration>) -> Request {
    Request::Run(Running {
        id: 5,
        command: command.to_vec(),
        timeout,
    })
}

fn report(outcome: Outcome, cut: bool, output: &[u8]) -> Reply {
    Reply::Report(Report {
        outcome,
        elapsed: Duration::from_millis(1234),
        cut,
        output: output.to_vec(),
    })
}

#[test]
fn every_request_decodes_to_itself() {
    for request in [
        Request::List,
        Request::Stats,
        Request::Read { id: 3, lines: None },
        Request::Read {
            id: 3,
            lines: Some(40),
        },
        Request::Output { id: 7 },
        Request::Position { id: 3, lines: None },
        Request::Position {
            id: 3,
            lines: Some(40),
        },
        Request::Since {
            id: 3,
            position: 12,
        },
        Request::Command { id: 7, number: 12 },
        Request::Screen { id: 5 },
        Request::Visible { id: 9 },
        Request::Selection { id: None },
        Request::Selection { id: Some(5) },
        Request::History { id: 6 },
        Request::Screenshot { id: 9 },
        Request::Send {
            id: 1,
            text: b"ls -l\r".to_vec(),
        },
        keys(&["ctrl+c", "shift+g", "ctrl++", "pagedown"]),
        paste("one\ntwo \u{3042}", false),
        paste("ls", true),
        opening(None, None, b""),
        opening(Some("/tmp/a b"), Some(2), b"echo hello\r"),
        background(None, None, b""),
        background(Some("/tmp/a b"), Some(2), b"echo hello\r"),
        splitting(false, false, None, b""),
        splitting(true, false, Some("/tmp/a b"), b"echo hello\r"),
        splitting(false, true, None, b"ls\r"),
        waiting(None, Until::default()),
        waiting(Some(Duration::from_millis(1500)), Until::default()),
        waiting(
            None,
            Until {
                text: Some("ready \u{3042}".to_owned()),
                ..Until::default()
            },
        ),
        waiting(
            None,
            Until {
                idle: Some(Duration::ZERO),
                ..Until::default()
            },
        ),
        waiting(
            None,
            Until {
                password: true,
                ..Until::default()
            },
        ),
        waiting(
            Some(Duration::from_millis(1500)),
            Until {
                text: Some("ready".to_owned()),
                idle: Some(Duration::from_millis(500)),
                password: true,
            },
        ),
        running(b"make test", None),
        running(
            "echo a\necho \u{3042}".as_bytes(),
            Some(Duration::from_secs(9)),
        ),
        Request::Focus { id: 6 },
        Request::Close { id: 8 },
        Request::Title {
            id: 2,
            text: "build \u{3042}".to_owned(),
        },
        Request::Title {
            id: 2,
            text: String::new(),
        },
        connecting("box", None, None),
        connecting("::1", Some(7422), Some(3)),
    ] {
        assert_eq!(Request::decode(&request.encode()), Some(request));
    }
}

#[test]
fn request_without_a_tab_that_reads_reaches_the_list_of_tabs() {
    for request in [
        Request::List,
        Request::Stats,
        Request::Selection { id: None },
    ] {
        assert_eq!(request.reach(), Reach::Tabs);
    }
}

#[test]
fn request_that_returns_what_a_tab_shows_or_waits_reads_its_tab() {
    for request in [
        Request::Read { id: 5, lines: None },
        Request::Output { id: 5 },
        Request::Command { id: 5, number: 3 },
        Request::Screen { id: 5 },
        Request::Visible { id: 5 },
        Request::Selection { id: Some(5) },
        Request::Position { id: 5, lines: None },
        Request::Since { id: 5, position: 0 },
        Request::History { id: 5 },
        Request::Screenshot { id: 5 },
        Request::Wait {
            id: 5,
            timeout: None,
            until: Until::default(),
        },
    ] {
        assert_eq!(request.reach(), Reach::Read(5));
    }
}

#[test]
fn request_that_types_or_acts_on_a_tab_changes_it() {
    for request in [
        Request::Send {
            id: 5,
            text: b"ls\r".to_vec(),
        },
        keys(&["ctrl+c"]),
        paste("ls", true),
        Request::Split(Splitting {
            id: 5,
            below: false,
            background: false,
            directory: None,
            input: Vec::new(),
        }),
        running(b"ls", None),
        Request::Focus { id: 5 },
        Request::Close { id: 5 },
        Request::Title {
            id: 5,
            text: String::new(),
        },
    ] {
        assert_eq!(request.reach(), Reach::Change(5));
    }
}

#[test]
fn open_and_connect_reach_a_new_tab() {
    for request in [
        opening(None, Some(5), b"ls\r"),
        background(None, Some(5), b""),
        connecting("box", None, Some(5)),
    ] {
        assert_eq!(request.reach(), Reach::Open);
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
        background: false,
        input: Vec::new(),
    });
    assert_eq!(Request::decode(&request.encode()), Some(request));
}

#[test]
fn longest_timeout_is_kept_as_the_most_milliseconds() {
    assert_eq!(
        Request::decode(&waiting(Some(Duration::MAX), Until::default()).encode()),
        Some(waiting(
            Some(Duration::from_millis(u64::MAX)),
            Until::default()
        ))
    );
}

#[test]
fn wait_without_a_condition_carries_only_the_tab_id_and_the_timeout() {
    assert_eq!(
        waiting(Some(Duration::from_secs(2)), Until::default()).encode(),
        b"wait\x004\x002000"
    );
}

#[test]
fn wait_with_a_condition_carries_the_text_the_idle_time_and_the_password_flag() {
    assert_eq!(
        waiting(
            None,
            Until {
                text: Some("ready".to_owned()),
                idle: Some(Duration::from_millis(500)),
                password: true
            }
        )
        .encode(),
        b"wait\x004\x00\x00ready\x00500\x001"
    );
}

#[test]
fn wait_for_a_text_that_is_not_utf8_is_malformed() {
    assert_eq!(Request::decode(b"wait\x001\x00\x00a\xFFb\x00\x00"), None);
}

#[test]
fn wait_with_an_unknown_password_flag_is_malformed() {
    assert_eq!(Request::decode(b"wait\x001\x00\x00\x00\x00yes"), None);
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
        b"visible",
        b"visible\x003\x00",
        b"selection",
        b"selection\x003\x00",
        b"position\x003",
        b"since\x003",
        b"since\x003\x0012\x00",
        b"command\x003",
        b"history\x003\x00",
        b"screenshot",
        b"screenshot\x003\x00a.png",
        b"send\x001",
        b"open\x00\x00",
        b"open-background\x00\x00",
        b"split\x001\x000\x000\x00",
        b"split\x001\x000\x000\x00\x00\x00",
        b"wait\x001\x00\x00",
        b"wait\x001\x00\x00ready\x00",
        b"wait\x001\x00\x00ready\x00\x00\x00",
        b"run\x001\x00",
        b"run\x001\x00\x00a\x00b",
        b"focus",
        b"focus\x001\x00",
        b"close",
        b"close\x001\x00",
        b"title\x001",
        b"title\x001\x00a\x00b",
        b"connect\x00box\x00",
        b"connect\x00box\x00\x00\x00",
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
        b"visible\x00",
        b"selection\x00x",
        b"position\x003\x00x",
        b"since\x003\x00",
        b"since\x003\x00-1",
        b"since\x003\x004294967296",
        b"command\x003\x00",
        b"command\x003\x00-1",
        b"history\x00x",
        b"screenshot\x00x",
        b"send\x00\xFF\x00a",
        b"open\x00\x00one\x00",
        b"open-background\x00\x00one\x00",
        b"split\x00\x000\x000\x00\x00",
        b"split\x001\x002\x000\x00\x00",
        b"split\x001\x000\x00\x00\x00",
        b"run\x00x\x00\x00ls",
        b"run\x001\x001.5\x00ls",
        b"wait\x001\x001.5",
        b"wait\x001\x00\x00\x001.5\x00",
        b"focus\x00x",
        b"close\x00",
        b"title\x00-1\x00a",
        b"connect\x00box\x00x\x00",
        b"connect\x00box\x00\x00x",
    ] {
        assert_eq!(Request::decode(bytes), None);
    }
}

#[test]
fn focus_and_close_carry_only_the_tab_id() {
    assert_eq!(Request::Focus { id: 12 }.encode(), b"focus\x0012");
    assert_eq!(Request::Close { id: 3 }.encode(), b"close\x003");
}

#[test]
fn command_follows_the_tab_id_with_the_number_of_the_command() {
    assert_eq!(
        Request::Command { id: 3, number: 12 }.encode(),
        b"command\x003\x0012"
    );
}

#[test]
fn history_carries_only_the_tab_id() {
    assert_eq!(Request::History { id: 3 }.encode(), b"history\x003");
}

#[test]
fn screenshot_carries_only_the_tab_id() {
    assert_eq!(Request::Screenshot { id: 9 }.encode(), b"screenshot\x009");
}

#[test]
fn open_and_open_in_the_background_differ_only_in_the_first_field() {
    assert_eq!(
        opening(Some("/tmp"), Some(4), b"ls\r").encode(),
        b"open\x00/tmp\x004\x00ls\r"
    );
    assert_eq!(
        background(Some("/tmp"), Some(4), b"ls\r").encode(),
        b"open-background\x00/tmp\x004\x00ls\r"
    );
}

#[test]
fn run_carries_the_timeout_in_milliseconds_before_the_command() {
    assert_eq!(
        running(b"ls -l", Some(Duration::from_secs(2))).encode(),
        b"run\x005\x002000\x00ls -l"
    );
}

#[test]
fn split_carries_the_tab_the_side_the_focus_the_directory_and_the_command() {
    assert_eq!(
        splitting(true, false, Some("/tmp"), b"ls\r").encode(),
        b"split\x007\x001\x000\x00/tmp\x00ls\r"
    );
}

#[test]
fn title_follows_the_tab_id_as_utf8() {
    assert_eq!(
        Request::Title {
            id: 4,
            text: "a \u{3042}".to_owned()
        }
        .encode(),
        "title\u{0}4\u{0}a \u{3042}".as_bytes()
    );
}

#[test]
fn empty_title_is_an_empty_last_field() {
    assert_eq!(
        Request::Title {
            id: 4,
            text: String::new()
        }
        .encode(),
        b"title\x004\x00"
    );
}

#[test]
fn connect_carries_the_host_the_port_and_the_tab() {
    assert_eq!(
        connecting("box", Some(22), Some(5)).encode(),
        b"connect\x00box\x0022\x005"
    );
}

#[test]
fn connect_without_a_port_or_a_tab_leaves_their_fields_empty() {
    assert_eq!(
        connecting("box", None, None).encode(),
        b"connect\x00box\x00\x00"
    );
}

#[test]
fn connect_with_an_empty_host_is_malformed() {
    assert_eq!(Request::decode(b"connect\x00\x0022\x00"), None);
}

#[test]
fn connect_with_a_port_above_65535_is_malformed() {
    assert_eq!(Request::decode(b"connect\x00box\x0065536\x00"), None);
}

#[test]
fn connect_with_a_host_that_is_not_utf8_is_malformed() {
    assert_eq!(Request::decode(b"connect\x00b\xFFx\x00\x00"), None);
}

#[test]
fn keys_are_sent_by_their_names() {
    assert_eq!(
        keys(&["ctrl+c", "up"]).encode(),
        b"keys\x005\x00ctrl+c\x00up"
    );
}

#[test]
fn keys_without_a_name_are_malformed() {
    assert_eq!(Request::decode(b"keys\x005"), None);
}

#[test]
fn keys_with_an_unknown_name_are_malformed() {
    assert_eq!(Request::decode(b"keys\x005\x00up\x00entr"), None);
}

#[test]
fn paste_that_is_not_utf8_is_malformed() {
    assert_eq!(Request::decode(b"paste\x005\x000\x00a\xFFb"), None);
}

#[test]
fn paste_with_an_enter_field_other_than_0_and_1_is_malformed() {
    assert_eq!(Request::decode(b"paste\x005\x002\x00a"), None);
}

#[test]
fn title_that_is_not_utf8_is_malformed() {
    assert_eq!(Request::decode(b"title\x001\x00a\xFFb"), None);
}

#[test]
fn every_reply_decodes_to_itself() {
    for reply in [
        Reply::Success(Vec::new()),
        Reply::Success(b"one\ntwo\n\x00three".to_vec()),
        Reply::Lost(b"12\none\n".to_vec()),
        Reply::Timeout(Vec::new()),
        Reply::Ended(b"1\n".to_vec()),
        Reply::Failure("no tab has the id 9".to_owned()),
        report(Outcome::Ended(Some(0)), false, b"one\ntwo\n"),
        report(Outcome::Ended(Some(-1)), true, b""),
        report(Outcome::Ended(None), false, b"\n"),
        report(Outcome::Running, true, b"partial"),
    ] {
        assert_eq!(Reply::decode(&reply.encode()), Some(reply));
    }
}

#[test]
fn reply_starts_with_its_status_line() {
    assert_eq!(Reply::Success(b"3\n".to_vec()).encode(), b"ok\n3\n");
    assert_eq!(Reply::Lost(b"3\n".to_vec()).encode(), b"lost\n3\n");
    assert_eq!(Reply::Timeout(Vec::new()).encode(), b"timeout\n");
    assert_eq!(Reply::Ended(b"1\n".to_vec()).encode(), b"ended\n1\n");
    assert_eq!(
        Reply::Failure("tab 2 is closed".to_owned()).encode(),
        b"error tab 2 is closed\n"
    );
}

#[test]
fn report_line_holds_the_outcome_the_milliseconds_and_the_cut() {
    assert_eq!(
        report(Outcome::Ended(Some(3)), false, b"out\n").encode(),
        b"report 3 1234 0\nout\n"
    );
    assert_eq!(
        report(Outcome::Ended(None), true, b"").encode(),
        b"report  1234 1\n"
    );
    assert_eq!(
        report(Outcome::Running, false, b"").encode(),
        b"report running 1234 0\n"
    );
}

#[test]
fn report_with_a_wrong_field_is_malformed() {
    for bytes in [
        b"report\n".as_slice(),
        b"report 0 12\n",
        b"report 0 12 0 0\n",
        b"report x 12 0\n",
        b"report 0 x 0\n",
        b"report 0 12 2\n",
    ] {
        assert_eq!(Reply::decode(bytes), None);
    }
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
