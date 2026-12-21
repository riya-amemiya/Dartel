#![cfg(unix)]

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::thread;
use std::time::{Duration, Instant};

use dartel_clipboard::{
    Error, MAX_INPUT, QUERY, Reply, STRAY, TIMEOUT, copy, encode, paste, receive,
};
use dartel_tty::Tty;
use dartel_vt::MAX_OSC_BYTES;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Termios, tcgetattr};

struct Chunks(VecDeque<io::Result<Vec<u8>>>);

impl Chunks {
    fn of(chunks: &[&[u8]]) -> Chunks {
        Chunks(chunks.iter().map(|chunk| Ok(chunk.to_vec())).collect())
    }
}

impl Read for Chunks {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.0.pop_front() {
            Some(Ok(mut chunk)) => {
                let count = chunk.len().min(buffer.len());
                buffer[..count].copy_from_slice(&chunk[..count]);
                if count < chunk.len() {
                    self.0.push_front(Ok(chunk.split_off(count)));
                }
                Ok(count)
            }
            Some(Err(error)) => Err(error),
            None => Ok(0),
        }
    }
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

struct Pasted {
    outcome: Result<(), Error>,
    output: Vec<u8>,
    errors: Vec<u8>,
    sent: Vec<u8>,
}

fn drive(answer: Option<&[u8]>, timeout: Duration) -> (Pasted, String, String) {
    let (mut master, slave) = pair();
    let before = modes(&tcgetattr(&slave).unwrap());
    let terminal = slave.try_clone().unwrap();
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        let mut errors = Vec::new();
        let outcome = paste(|| Tty::new(terminal), timeout, &mut output, &mut errors);
        (outcome, output, errors)
    });
    let mut sent = Vec::new();
    read_until(&mut master, &mut sent, QUERY);
    if let Some(answer) = answer {
        master.write_all(answer).unwrap();
    }
    let (outcome, output, errors) = worker.join().unwrap();
    let pasted = Pasted {
        outcome,
        output,
        errors,
        sent,
    };
    (pasted, before, modes(&tcgetattr(&slave).unwrap()))
}

fn received(chunks: &[&[u8]]) -> Result<Reply, Error> {
    receive(Chunks::of(chunks))
}

fn data(chunks: &[&[u8]]) -> Vec<u8> {
    received(chunks).unwrap().data
}

#[test]
fn text_becomes_one_osc_52_sequence_for_the_clipboard_ended_by_st() {
    assert_eq!(encode(&b"hi"[..]).unwrap(), b"\x1b]52;c;aGk=\x1b\\");
}

#[test]
fn empty_input_becomes_a_sequence_with_empty_data() {
    assert_eq!(encode(&b""[..]).unwrap(), b"\x1b]52;c;\x1b\\");
}

#[test]
fn utf8_text_beyond_ascii_is_encoded() {
    assert_eq!(
        encode("\u{e9}\u{3042}".as_bytes()).unwrap(),
        b"\x1b]52;c;w6njgYI=\x1b\\"
    );
}

#[test]
fn input_at_the_limit_fits_in_one_osc_string() {
    let sequence = encode(io::repeat(b'a').take(MAX_INPUT as u64)).unwrap();
    assert!(sequence.len() - b"\x1b]".len() - b"\x1b\\".len() <= MAX_OSC_BYTES);
}

#[test]
fn one_byte_past_the_limit_would_not_fit_in_one_osc_string() {
    assert!(b"52;c;".len() + (MAX_INPUT + 1).div_ceil(3) * 4 > MAX_OSC_BYTES);
}

#[test]
fn input_past_the_limit_is_refused() {
    let outcome = encode(io::repeat(b'a').take(MAX_INPUT as u64 + 1));
    assert!(matches!(outcome, Err(Error::TooLong)));
}

#[test]
fn input_that_is_not_utf8_is_refused() {
    assert!(matches!(encode(&b"a\xffb"[..]), Err(Error::NotUtf8)));
}

#[test]
fn failure_to_read_the_input_is_reported() {
    let input = Chunks(VecDeque::from([Err(io::Error::other("gone"))]));
    assert!(matches!(encode(input), Err(Error::Io(_))));
}

#[test]
fn copy_writes_the_sequence_to_the_terminal() {
    let (mut master, slave) = pair();
    let terminal = slave.try_clone().unwrap();
    copy(&b"flag{x}"[..], || Tty::new(terminal)).unwrap();
    let mut written = Vec::new();
    read_until(&mut master, &mut written, b"\x1b\\");
    assert_eq!(written, b"\x1b]52;c;ZmxhZ3t4fQ==\x1b\\");
}

#[test]
fn copy_of_input_that_is_not_utf8_opens_no_terminal() {
    let outcome = copy(&b"\xff"[..], || panic!("the terminal was opened"));
    assert!(matches!(outcome, Err(Error::NotUtf8)));
}

#[test]
fn copy_of_input_past_the_limit_opens_no_terminal() {
    let outcome = copy(io::repeat(b'a').take(MAX_INPUT as u64 + 1), || {
        panic!("the terminal was opened")
    });
    assert!(matches!(outcome, Err(Error::TooLong)));
}

#[test]
fn copy_reports_a_failure_to_open_the_terminal() {
    let outcome = copy(&b"a"[..], || Err(io::Error::other("no terminal")));
    assert!(matches!(outcome, Err(Error::Io(_))));
}

#[test]
fn query_asks_for_the_clipboard_and_ends_with_st() {
    assert_eq!(QUERY, b"\x1b]52;c;?\x1b\\");
}

#[test]
fn reply_ended_by_bel_is_decoded() {
    assert_eq!(data(&[b"\x1b]52;c;aGk=\x07"]), b"hi");
}

#[test]
fn reply_ended_by_st_is_decoded() {
    assert_eq!(data(&[b"\x1b]52;c;aGk=\x1b\\"]), b"hi");
}

#[test]
fn reply_split_inside_its_introducer_is_decoded() {
    assert_eq!(data(&[b"\x1b]5", b"2;c;aGk=\x07"]), b"hi");
}

#[test]
fn reply_split_inside_its_data_over_several_reads_is_decoded() {
    assert_eq!(data(&[b"\x1b]52;c;a", b"G", b"k=", b"\x07"]), b"hi");
}

#[test]
fn reply_split_between_escape_and_backslash_is_decoded() {
    assert_eq!(data(&[b"\x1b]52;c;aGk=\x1b", b"\\"]), b"hi");
}

#[test]
fn reply_naming_another_selection_is_decoded() {
    assert_eq!(data(&[b"\x1b]52;s0;aGk=\x07"]), b"hi");
}

#[test]
fn reply_without_padding_is_decoded() {
    assert_eq!(data(&[b"\x1b]52;c;aGk\x07"]), b"hi");
}

#[test]
fn reply_with_empty_data_gives_nothing() {
    assert_eq!(data(&[b"\x1b]52;c;\x07"]), b"");
}

#[test]
fn reply_that_is_not_utf8_is_kept_as_it_is() {
    assert_eq!(data(&[b"\x1b]52;c;/w==\x07"]), b"\xff");
}

#[test]
fn reply_of_more_than_one_read_buffer_is_decoded() {
    let text = vec![b'z'; 100_000];
    let reply = [
        b"\x1b]52;c;",
        &hc_internal::base64::encode(&text)[..],
        b"\x07",
    ]
    .concat();
    assert_eq!(data(&[&reply[..5000], &reply[5000..]]), text);
}

#[test]
fn no_reply_is_reported_as_no_answer() {
    assert!(matches!(received(&[]), Err(Error::NoAnswer)));
}

#[test]
fn reply_cut_off_before_its_end_is_reported_as_no_answer() {
    assert!(matches!(
        received(&[b"\x1b]52;c;aGk="]),
        Err(Error::NoAnswer)
    ));
}

#[test]
fn typed_keys_without_a_reply_are_reported_as_no_answer() {
    assert!(matches!(
        received(&[b"abc", b"\x1b[A"]),
        Err(Error::NoAnswer)
    ));
}

#[test]
fn reply_with_damaged_base64_is_refused() {
    assert!(matches!(
        received(&[b"\x1b]52;c;a!k=\x07"]),
        Err(Error::Damaged)
    ));
}

#[test]
fn reply_with_one_letter_left_over_is_refused() {
    assert!(matches!(
        received(&[b"\x1b]52;c;aGkxa\x07"]),
        Err(Error::Damaged)
    ));
}

#[test]
fn reply_without_a_data_parameter_is_refused() {
    assert!(matches!(received(&[b"\x1b]52;c\x07"]), Err(Error::Damaged)));
}

#[test]
fn escape_inside_the_reply_that_starts_no_st_damages_the_data() {
    assert!(matches!(
        received(&[b"\x1b]52;c;aG\x1b[Ak=\x07"]),
        Err(Error::Damaged)
    ));
}

fn reply_with_osc_string_of(length: usize, terminator: &[u8]) -> Vec<u8> {
    let head = b"52;c;";
    let mut reply = b"\x1b]".to_vec();
    reply.extend_from_slice(head);
    reply.resize(2 + length, b'A');
    reply.extend_from_slice(terminator);
    reply
}

#[test]
fn reply_with_an_osc_string_at_the_limit_is_accepted() {
    let reply = reply_with_osc_string_of(MAX_OSC_BYTES, b"\x1b\\");
    assert!(received(&[&reply]).is_ok());
}

#[test]
fn reply_with_an_osc_string_one_byte_past_the_limit_is_refused() {
    let reply = reply_with_osc_string_of(MAX_OSC_BYTES + 1, b"\x07");
    assert!(matches!(received(&[&reply]), Err(Error::LongReply)));
}

#[test]
fn unterminated_reply_past_the_limit_is_refused_before_the_timeout() {
    let reply = reply_with_osc_string_of(MAX_OSC_BYTES + 1, b"");
    assert!(matches!(received(&[&reply]), Err(Error::LongReply)));
}

#[test]
fn unterminated_reply_past_the_limit_ending_in_escape_is_refused() {
    let reply = reply_with_osc_string_of(MAX_OSC_BYTES + 1, b"\x1b");
    assert!(matches!(received(&[&reply]), Err(Error::LongReply)));
}

#[test]
fn failure_to_read_the_reply_is_reported() {
    let input = Chunks(VecDeque::from([Err(io::Error::other("gone"))]));
    assert!(matches!(receive(input), Err(Error::Io(_))));
}

#[test]
fn reply_alone_has_no_stray_bytes() {
    assert_eq!(received(&[b"\x1b]52;c;aGk=\x07"]).unwrap().stray, 0);
}

#[test]
fn bytes_before_the_reply_are_counted_and_kept_out_of_the_data() {
    assert_eq!(
        received(&[b"ab", b"\x1b[A\x1b]52;c;aGk=\x07"]).unwrap(),
        Reply {
            data: b"hi".to_vec(),
            stray: 5,
        }
    );
}

#[test]
fn bytes_after_the_reply_in_the_same_read_are_counted_and_kept_out_of_the_data() {
    assert_eq!(
        received(&[b"\x1b]52;c;aGk=\x1b\\xyz"]).unwrap(),
        Reply {
            data: b"hi".to_vec(),
            stray: 3,
        }
    );
}

#[test]
fn bytes_after_the_reply_in_a_later_read_are_not_read() {
    let mut input = Chunks::of(&[b"\x1b]52;c;aGk=\x07", b"later"]);
    receive(&mut input).unwrap();
    assert_eq!(input.0.len(), 1);
}

#[test]
fn timeout_is_two_seconds() {
    assert_eq!(TIMEOUT, Duration::from_secs(2));
}

#[test]
fn paste_sends_the_query_to_the_terminal() {
    let (pasted, _, _) = drive(Some(b"\x1b]52;c;aGk=\x07"), TIMEOUT);
    assert_eq!(pasted.sent, QUERY);
}

#[test]
fn paste_writes_the_decoded_reply_to_the_output() {
    let (pasted, _, _) = drive(Some(b"\x1b]52;c;ZmxhZ3t4fQ==\x1b\\"), TIMEOUT);
    pasted.outcome.unwrap();
    assert_eq!(pasted.output, b"flag{x}");
}

#[test]
fn paste_without_stray_bytes_writes_no_warning() {
    let (pasted, _, _) = drive(Some(b"\x1b]52;c;aGk=\x07"), TIMEOUT);
    assert_eq!(pasted.errors, b"");
}

#[test]
fn paste_with_bytes_around_the_reply_warns_on_the_error_output() {
    let (pasted, _, _) = drive(Some(b"q\x1b]52;c;aGk=\x07w"), TIMEOUT);
    assert_eq!(pasted.output, b"hi");
    assert_eq!(pasted.errors, STRAY.as_bytes());
}

#[test]
fn paste_without_an_answer_fails_after_the_timeout() {
    let start = Instant::now();
    let (pasted, _, _) = drive(None, Duration::from_millis(300));
    assert!(matches!(pasted.outcome, Err(Error::NoAnswer)));
    assert!(start.elapsed() >= Duration::from_millis(250));
}

#[test]
fn paste_without_an_answer_writes_no_output() {
    let (pasted, _, _) = drive(None, Duration::from_millis(100));
    assert_eq!(pasted.output, b"");
}

#[test]
fn paste_restores_the_terminal() {
    let (_, before, after) = drive(Some(b"\x1b]52;c;aGk=\x07"), TIMEOUT);
    assert_eq!(after, before);
}

#[test]
fn paste_restores_the_terminal_after_no_answer() {
    let (_, before, after) = drive(None, Duration::from_millis(100));
    assert_eq!(after, before);
}

#[test]
fn paste_reports_a_failure_to_open_the_terminal() {
    let outcome = paste(
        || Err(io::Error::other("no terminal")),
        TIMEOUT,
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(outcome, Err(Error::Io(_))));
}

#[test]
fn paste_reports_a_file_that_is_not_a_terminal() {
    let outcome = paste(
        || Tty::new(File::open("/dev/null")?),
        TIMEOUT,
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(outcome, Err(Error::Io(_))));
}

#[test]
fn refusal_of_long_input_names_the_limit() {
    assert_eq!(
        Error::TooLong.to_string(),
        format!(
            "the input is longer than {MAX_INPUT} bytes, the most that one clipboard sequence carries"
        )
    );
}

#[test]
fn refusal_of_input_that_is_not_utf8_says_so() {
    assert_eq!(Error::NotUtf8.to_string(), "the input is not UTF-8 text");
}

#[test]
fn no_answer_says_the_terminal_must_allow_reading_the_clipboard() {
    assert_eq!(
        Error::NoAnswer.to_string(),
        "the terminal did not answer the clipboard query, and it must allow programs to read the clipboard"
    );
}

#[test]
fn damaged_reply_says_so() {
    assert_eq!(
        Error::Damaged.to_string(),
        "the terminal answered the clipboard query with damaged data"
    );
}

#[test]
fn long_reply_names_the_limit_of_the_osc_string() {
    assert_eq!(
        Error::LongReply.to_string(),
        format!(
            "the terminal answered the clipboard query with an OSC string longer than {MAX_OSC_BYTES} bytes"
        )
    );
}

#[test]
fn input_output_error_shows_its_own_message() {
    assert_eq!(Error::Io(io::Error::other("gone")).to_string(), "gone");
}
