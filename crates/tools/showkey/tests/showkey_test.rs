#![cfg(unix)]

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::thread;

use dartel_showkey::{Error, INSTRUCTIONS, POP, PUSH, format, is_exit, run, session};
use dartel_tty::Tty;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Termios, tcgetattr};

struct Keys(VecDeque<io::Result<Vec<u8>>>);

impl Keys {
    fn of(keys: &[&[u8]]) -> Keys {
        Keys(keys.iter().map(|key| Ok(key.to_vec())).collect())
    }
}

impl Read for Keys {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.pop_front() {
            Some(Ok(key)) => {
                buffer[..key.len()].copy_from_slice(&key);
                Ok(key.len())
            }
            Some(Err(error)) => Err(error),
            None => Ok(0),
        }
    }
}

fn shown(kitty: bool, keys: Keys) -> Vec<u8> {
    let mut output = Vec::new();
    session(kitty, keys, &mut output).unwrap();
    output
}

fn parse(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut parsed = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match &bytes[index..] {
            [b'\\', b'\\', ..] => {
                parsed.push(b'\\');
                index += 2;
            }
            [b'\\', b'x', high, low, ..] => {
                parsed.push(
                    u8::from_str_radix(&format!("{}{}", *high as char, *low as char), 16).unwrap(),
                );
                index += 4;
            }
            [byte, ..] => {
                assert!(byte.is_ascii_graphic() && *byte != b'\\');
                parsed.push(*byte);
                index += 1;
            }
            [] => unreachable!(),
        }
    }
    parsed
}

fn pair() -> (File, File) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(OpenptFlags::NOCTTY.bits() as i32)
        .open(OsStr::from_bytes(
            ptsname(&master, Vec::new()).unwrap().as_bytes(),
        ))
        .unwrap();
    (File::from(master), slave)
}

fn modes(attributes: &Termios) -> String {
    format!(
        "{:?} {:?} {:?} {:?}",
        attributes.input_modes,
        attributes.output_modes,
        attributes.control_modes,
        attributes.local_modes.difference(LocalModes::PENDIN)
    )
}

fn read_until(master: &mut File, output: &mut Vec<u8>, needle: &[u8]) {
    let mut buffer = [0; 256];
    while !output.windows(needle.len()).any(|window| window == needle) {
        let count = master.read(&mut buffer).unwrap();
        output.extend_from_slice(&buffer[..count]);
    }
}

fn drive(kitty: bool) -> (Vec<u8>, String, String) {
    let (mut master, slave) = pair();
    let before = modes(&tcgetattr(&slave).unwrap());
    let input = slave.try_clone().unwrap();
    let terminal = slave.try_clone().unwrap();
    let worker = thread::spawn(move || run(input, || Tty::new(terminal), kitty));
    let mut output = Vec::new();
    read_until(&mut master, &mut output, b"to quit.");
    master.write_all(b"\x1b[A").unwrap();
    read_until(&mut master, &mut output, b"\\x1b[A\r\n");
    master.write_all(b"\x04").unwrap();
    read_until(&mut master, &mut output, b"\\x04\r\n");
    worker.join().unwrap().unwrap();
    if kitty {
        read_until(&mut master, &mut output, POP);
    }
    (output, before, modes(&tcgetattr(&slave).unwrap()))
}

#[test]
fn printable_ascii_is_shown_as_it_is() {
    assert_eq!(format(b"az~!AZ09"), "az~!AZ09");
}

#[test]
fn backslash_is_doubled() {
    assert_eq!(format(b"\\"), "\\\\");
}

#[test]
fn control_byte_is_shown_as_hex() {
    assert_eq!(format(b"\x1b[A"), "\\x1b[A");
}

#[test]
fn space_is_shown_as_hex() {
    assert_eq!(format(b" "), "\\x20");
}

#[test]
fn delete_is_shown_as_hex() {
    assert_eq!(format(b"\x7f"), "\\x7f");
}

#[test]
fn bytes_above_ascii_are_shown_as_hex() {
    assert_eq!(format("\u{e9}".as_bytes()), "\\xc3\\xa9");
}

#[test]
fn every_byte_value_reads_back_as_itself() {
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(parse(&format(&bytes)), bytes);
}

#[test]
fn lone_ctrl_c_ends_the_session() {
    assert!(is_exit(b"\x03"));
}

#[test]
fn lone_ctrl_d_ends_the_session() {
    assert!(is_exit(b"\x04"));
}

#[test]
fn ctrl_c_among_other_bytes_does_not_end_the_session() {
    assert!(!is_exit(b"a\x03"));
}

#[test]
fn other_key_does_not_end_the_session() {
    assert!(!is_exit(b"q"));
}

#[test]
fn kitty_ctrl_c_ends_the_session() {
    assert!(is_exit(b"\x1b[99;5u"));
}

#[test]
fn kitty_ctrl_d_ends_the_session() {
    assert!(is_exit(b"\x1b[100;5u"));
}

#[test]
fn kitty_ctrl_c_with_caps_lock_ends_the_session() {
    assert!(is_exit(b"\x1b[99;69u"));
}

#[test]
fn kitty_ctrl_d_with_num_lock_ends_the_session() {
    assert!(is_exit(b"\x1b[100;133u"));
}

#[test]
fn kitty_ctrl_shift_c_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[99;6u"));
}

#[test]
fn kitty_ctrl_e_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[101;5u"));
}

#[test]
fn kitty_c_without_modifiers_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[99u"));
}

#[test]
fn kitty_modifier_of_zero_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[99;0u"));
}

#[test]
fn kitty_modifier_that_is_not_a_number_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[99;xu"));
}

#[test]
fn kitty_code_that_is_not_a_number_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[x;5u"));
}

#[test]
fn kitty_body_that_is_not_utf8_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[\xff;5u"));
}

#[test]
fn sequence_without_the_u_ending_does_not_end_the_session() {
    assert!(!is_exit(b"\x1b[99;5A"));
}

#[test]
fn each_read_is_shown_on_its_own_line() {
    assert_eq!(
        shown(false, Keys::of(&[b"\x1b[A", b"a"])),
        b"\\x1b[A\r\na\r\n"
    );
}

#[test]
fn ctrl_c_is_shown_and_ends_the_session() {
    assert_eq!(
        shown(false, Keys::of(&[b"a", b"\x03", b"b"])),
        b"a\r\n\\x03\r\n"
    );
}

#[test]
fn ctrl_d_is_shown_and_ends_the_session() {
    assert_eq!(shown(false, Keys::of(&[b"\x04", b"b"])), b"\\x04\r\n");
}

#[test]
fn end_of_input_ends_the_session() {
    assert_eq!(shown(false, Keys::of(&[b"a"])), b"a\r\n");
}

#[test]
fn push_sets_the_flag_that_reports_all_keys_as_escape_codes() {
    assert_eq!(PUSH, b"\x1b[>8u");
}

#[test]
fn pop_removes_one_entry_of_the_stack() {
    assert_eq!(POP, b"\x1b[<1u");
}

#[test]
fn kitty_session_pushes_before_the_keys_and_pops_after_them() {
    assert_eq!(
        shown(true, Keys::of(&[b"\x1b[99;5u"])),
        [PUSH, b"\\x1b[99;5u\r\n", POP].concat()
    );
}

#[test]
fn kitty_session_pops_after_a_failed_read() {
    let mut output = Vec::new();
    let keys = Keys(VecDeque::from([Err(io::Error::other("gone"))]));
    assert!(session(true, keys, &mut output).is_err());
    assert_eq!(output, [PUSH, POP].concat());
}

#[test]
fn session_without_kitty_writes_no_protocol_sequence() {
    assert_eq!(shown(false, Keys::of(&[])), b"");
}

#[test]
fn input_that_is_not_a_terminal_is_refused() {
    let outcome = run(
        File::open("/dev/null").unwrap(),
        || panic!("the terminal was opened"),
        false,
    );
    assert!(matches!(outcome, Err(Error::Terminal)));
}

#[test]
fn failure_to_open_the_terminal_is_reported() {
    let (_master, slave) = pair();
    let outcome = run(slave, || Err(io::Error::other("no terminal")), false);
    assert!(matches!(outcome, Err(Error::Io(_))));
}

#[test]
fn refusal_names_standard_input() {
    assert_eq!(
        Error::Terminal.to_string(),
        "standard input is not a terminal"
    );
}

#[test]
fn input_output_error_shows_its_own_message() {
    assert_eq!(Error::Io(io::Error::other("gone")).to_string(), "gone");
}

#[test]
fn run_shows_the_instructions_before_the_keys() {
    let (output, _, _) = drive(false);
    assert!(output.starts_with(INSTRUCTIONS.replace('\n', "\r\n").as_bytes()));
}

#[test]
fn run_shows_each_key_and_ends_at_ctrl_d() {
    let (output, _, _) = drive(false);
    assert!(output.ends_with(b"\\x1b[A\r\n\\x04\r\n"));
}

#[test]
fn run_restores_the_terminal() {
    let (_, before, after) = drive(false);
    assert_eq!(after, before);
}

#[test]
fn run_with_kitty_pushes_and_pops_the_flags() {
    let (output, _, _) = drive(true);
    let position = |needle: &[u8]| {
        output
            .windows(needle.len())
            .position(|window| window == needle)
    };
    assert!(position(PUSH) < position(b"\\x1b[A\r\n"));
    assert!(output.ends_with(&[b"\\x04\r\n", POP].concat()));
}
