#![cfg(unix)]

use std::env;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_remote::client::{
    Choice, Error, Event, Target, alive, choice, dial_within, identity, menu, next, sessions, start,
};
use dartel_remote::frame::{self, Entry, Frame};
use dartel_remote::keys::{self, Identity, PublicKey, read_identity, read_known, remember};
use dartel_remote::transport::{self, Reader, Writer, accept, connect};

const SHORT: Duration = Duration::from_millis(300);
const LONG: Duration = Duration::from_secs(10);

fn scratch(name: &str) -> PathBuf {
    let path = env::temp_dir().join(format!("dartel-client-{}-{name}", std::process::id()));
    if path.exists() {
        fs::remove_dir_all(&path).unwrap();
    }
    fs::create_dir_all(&path).unwrap();
    path
}

fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

fn target(address: SocketAddr) -> Target {
    Target {
        host: "127.0.0.1".to_owned(),
        port: address.port(),
    }
}

fn entry(id: u64, title: &str, attached: bool) -> Entry {
    Entry {
        id,
        title: title.to_owned(),
        attached,
        running: false,
    }
}

fn host(
    identity: Identity,
    allowed: bool,
    peer: impl FnOnce(Option<(Reader, Writer)>) + Send + 'static,
) -> (Target, JoinHandle<()>) {
    let (listener, address) = listener();
    let thread = thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        peer(
            accept(stream, &identity, |_| allowed)
                .ok()
                .map(|(channel, _)| channel.split()),
        );
    });
    (target(address), thread)
}

struct Stalled;

impl Write for Stalled {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::WouldBlock.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn first_frame(halves: Option<(Reader, Writer)>) -> Result<Frame, frame::Error> {
    let (reader, _writer) = halves.unwrap();
    frame::read(reader)
}

fn scripted(
    peer: impl FnOnce(Reader, Writer) + Send + 'static,
) -> (Reader, Writer, JoinHandle<()>) {
    let (listener, address) = listener();
    let thread = thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        let (channel, _) = accept(stream, &Identity::generate().unwrap(), |_| true).unwrap();
        let (reader, writer) = channel.split();
        peer(reader, writer);
    });
    let (channel, _) = connect(
        TcpStream::connect(address).unwrap(),
        &Identity::generate().unwrap(),
    )
    .unwrap();
    let (reader, writer) = channel.split();
    (reader, writer, thread)
}

fn answering(sent: Frame) -> (Reader, Writer, JoinHandle<Frame>) {
    let (listener, address) = listener();
    let thread = thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        let (channel, _) = accept(stream, &Identity::generate().unwrap(), |_| true).unwrap();
        let (mut reader, mut writer) = channel.split();
        let received = frame::read(&mut reader).unwrap();
        frame::write(&mut writer, &sent).unwrap();
        received
    });
    let (channel, _) = connect(
        TcpStream::connect(address).unwrap(),
        &Identity::generate().unwrap(),
    )
    .unwrap();
    let (reader, writer) = channel.split();
    (reader, writer, thread)
}

#[test]
fn target_name_joins_the_host_and_the_port() {
    assert_eq!(
        Target {
            host: "example.com".to_owned(),
            port: 7422
        }
        .name(),
        "example.com:7422"
    );
}

#[test]
fn target_name_puts_an_ipv6_address_in_brackets() {
    assert_eq!(
        Target {
            host: "::1".to_owned(),
            port: 22
        }
        .name(),
        "[::1]:22"
    );
}

#[test]
fn identity_is_generated_and_written_when_the_file_is_missing() {
    let directory = scratch("generated");
    let made = identity(&directory).unwrap();
    assert_eq!(read_identity(&directory).unwrap(), Some(made));
}

#[test]
fn identity_of_an_existing_file_is_kept() {
    let directory = scratch("kept");
    let kept = Identity::generate().unwrap();
    keys::write_identity(&directory, &kept).unwrap();
    assert_eq!(identity(&directory).unwrap(), kept);
}

#[test]
fn identity_of_a_damaged_file_is_an_identity_error() {
    let directory = scratch("damaged");
    fs::write(directory.join(keys::IDENTITY), "not base64!\n").unwrap();
    assert!(matches!(identity(&directory), Err(Error::Identity(_))));
}

#[test]
fn identity_that_cannot_be_written_is_a_save_error() {
    let directory = scratch("unsaved");
    fs::create_dir(directory.join(format!("{}.{}.tmp", keys::IDENTITY, std::process::id())))
        .unwrap();
    assert!(matches!(identity(&directory), Err(Error::Save(_))));
}

#[test]
fn dial_remembers_the_key_of_an_unknown_host() {
    let directory = scratch("unknown");
    let key = Identity::generate().unwrap();
    let expected = key.public;
    let (target, thread) = host(key, true, drop);
    dial_within(&target, &directory, LONG, LONG).unwrap();
    thread.join().unwrap();
    assert_eq!(read_known(&directory).unwrap().hosts[0].key, expected);
}

#[test]
fn dial_names_the_remembered_host_with_its_port() {
    let directory = scratch("named");
    let (target, thread) = host(Identity::generate().unwrap(), true, drop);
    dial_within(&target, &directory, LONG, LONG).unwrap();
    thread.join().unwrap();
    assert_eq!(read_known(&directory).unwrap().hosts[0].name, target.name());
}

#[test]
fn dial_goes_on_with_the_remembered_key_of_a_host() {
    let directory = scratch("same");
    let key = Identity::generate().unwrap();
    let public = key.public;
    let (target, thread) = host(key, true, |halves| {
        assert_eq!(first_frame(halves).unwrap(), Frame::List);
    });
    remember(&directory, &target.name(), &public).unwrap();
    let (reader, mut writer) = dial_within(&target, &directory, LONG, LONG).unwrap();
    frame::write(&mut writer, &Frame::List).unwrap();
    thread.join().unwrap();
    drop(reader);
}

#[test]
fn dial_refuses_a_host_whose_key_changed() {
    let directory = scratch("changed");
    let key = Identity::generate().unwrap();
    let offered = key.public;
    let (target, thread) = host(key, true, drop);
    let known = PublicKey([3; 32]);
    remember(&directory, &target.name(), &known).unwrap();
    let refused = dial_within(&target, &directory, LONG, LONG).unwrap_err();
    thread.join().unwrap();
    assert!(matches!(
        refused,
        Error::Changed { known: held, offered: shown, .. } if held == known && shown == offered
    ));
}

#[test]
fn dial_with_a_changed_key_sends_no_frame() {
    let directory = scratch("silent");
    let (target, thread) = host(Identity::generate().unwrap(), true, |halves| {
        assert!(matches!(first_frame(halves), Err(frame::Error::Closed)));
    });
    remember(&directory, &target.name(), &PublicKey([4; 32])).unwrap();
    assert!(dial_within(&target, &directory, LONG, LONG).is_err());
    thread.join().unwrap();
}

#[test]
fn dial_with_a_changed_key_keeps_the_known_hosts_file() {
    let directory = scratch("unchanged");
    let (target, thread) = host(Identity::generate().unwrap(), true, drop);
    let known = PublicKey([5; 32]);
    remember(&directory, &target.name(), &known).unwrap();
    assert!(dial_within(&target, &directory, LONG, LONG).is_err());
    thread.join().unwrap();
    assert_eq!(read_known(&directory).unwrap().hosts.len(), 1);
}

#[test]
fn dial_passes_on_a_host_that_refuses_the_key_of_the_guest() {
    let directory = scratch("refused");
    let (target, thread) = host(Identity::generate().unwrap(), false, drop);
    let refused = dial_within(&target, &directory, LONG, LONG).unwrap_err();
    thread.join().unwrap();
    assert!(matches!(
        refused,
        Error::Transport(transport::Error::Refused)
    ));
}

#[test]
fn dial_to_a_closed_port_is_unreachable() {
    let directory = scratch("closed");
    let address = listener().1;
    assert!(matches!(
        dial_within(&target(address), &directory, LONG, LONG),
        Err(Error::Unreachable(_))
    ));
}

#[test]
fn dial_to_a_host_that_never_answers_times_out() {
    let directory = scratch("silent-host");
    let (listener, address) = listener();
    let thread = thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        thread::sleep(SHORT * 2);
        drop(stream);
    });
    assert!(matches!(
        dial_within(&target(address), &directory, SHORT, LONG),
        Err(Error::Timeout)
    ));
    thread.join().unwrap();
}

#[test]
fn dial_with_a_host_that_goes_silent_fails_the_read_within_the_silence() {
    let directory = scratch("quiet-host");
    let (done, finished) = mpsc::channel::<()>();
    let (target, thread) = host(Identity::generate().unwrap(), true, move |halves| {
        let _halves = halves;
        let _ = finished.recv();
    });
    let (reader, _writer) = dial_within(&target, &directory, LONG, SHORT).unwrap();
    let started = Instant::now();
    assert!(matches!(next(reader), Err(Error::Silent)));
    assert!(started.elapsed() < LONG);
    drop(done);
    thread.join().unwrap();
}

#[test]
fn dial_refuses_a_silence_of_zero() {
    let directory = scratch("zero-silence");
    let (target, thread) = host(Identity::generate().unwrap(), true, drop);
    assert!(matches!(
        dial_within(&target, &directory, LONG, Duration::ZERO),
        Err(Error::Transport(transport::Error::Io(_)))
    ));
    thread.join().unwrap();
}

#[test]
fn dial_to_a_name_that_does_not_resolve_says_so() {
    let directory = scratch("resolve");
    assert!(matches!(
        dial_within(
            &Target {
                host: "dartel.invalid".to_owned(),
                port: 7422
            },
            &directory,
            LONG,
            LONG
        ),
        Err(Error::Resolve(_))
    ));
}

#[test]
fn sessions_asks_with_a_list_frame() {
    let (reader, writer, thread) = answering(Frame::Sessions(Vec::new()));
    sessions(reader, writer).unwrap();
    assert_eq!(thread.join().unwrap(), Frame::List);
}

#[test]
fn sessions_keeps_only_the_detached_entries() {
    let (reader, writer, thread) = answering(Frame::Sessions(vec![
        entry(1, "vim", true),
        entry(2, "build", false),
    ]));
    assert_eq!(
        sessions(reader, writer).unwrap(),
        vec![entry(2, "build", false)]
    );
    thread.join().unwrap();
}

#[test]
fn sessions_skips_an_alive_before_the_sessions() {
    let (reader, writer, thread) = scripted(|mut reader, mut writer| {
        frame::read(&mut reader).unwrap();
        frame::write(&mut writer, &Frame::Alive).unwrap();
        frame::write(
            &mut writer,
            &Frame::Sessions(vec![entry(2, "build", false)]),
        )
        .unwrap();
    });
    assert_eq!(
        sessions(reader, writer).unwrap(),
        vec![entry(2, "build", false)]
    );
    thread.join().unwrap();
}

#[test]
fn sessions_passes_on_an_error_of_the_host() {
    let (reader, writer, thread) = answering(Frame::Error("busy".to_owned()));
    assert!(matches!(
        sessions(reader, writer),
        Err(Error::Host(message)) if message == "busy"
    ));
    thread.join().unwrap();
}

#[test]
fn sessions_refuses_a_frame_out_of_order() {
    let (reader, writer, thread) = answering(Frame::Attached { id: 1 });
    assert!(matches!(sessions(reader, writer), Err(Error::Unexpected)));
    thread.join().unwrap();
}

#[test]
fn start_with_open_sends_the_size_of_the_window() {
    let (reader, writer, thread) = answering(Frame::Attached { id: 4 });
    start(reader, writer, Choice::Open, 120, 30).unwrap();
    assert_eq!(
        thread.join().unwrap(),
        Frame::Open {
            cols: 120,
            rows: 30
        }
    );
}

#[test]
fn start_with_attach_sends_the_id_and_the_size_of_the_window() {
    let (reader, writer, thread) = answering(Frame::Attached { id: 6 });
    start(reader, writer, Choice::Attach(6), 80, 24).unwrap();
    assert_eq!(
        thread.join().unwrap(),
        Frame::Attach {
            id: 6,
            cols: 80,
            rows: 24
        }
    );
}

#[test]
fn start_returns_the_id_that_the_host_attached() {
    let (reader, writer, thread) = answering(Frame::Attached { id: 9 });
    assert_eq!(start(reader, writer, Choice::Open, 80, 24).unwrap(), 9);
    thread.join().unwrap();
}

#[test]
fn start_skips_an_alive_before_attached() {
    let (reader, writer, thread) = scripted(|mut reader, mut writer| {
        frame::read(&mut reader).unwrap();
        frame::write(&mut writer, &Frame::Alive).unwrap();
        frame::write(&mut writer, &Frame::Attached { id: 5 }).unwrap();
    });
    assert_eq!(start(reader, writer, Choice::Open, 80, 24).unwrap(), 5);
    thread.join().unwrap();
}

#[test]
fn start_passes_on_an_error_of_the_host() {
    let (reader, writer, thread) = answering(Frame::Error("no such session".to_owned()));
    assert!(matches!(
        start(reader, writer, Choice::Attach(2), 80, 24),
        Err(Error::Host(message)) if message == "no such session"
    ));
    thread.join().unwrap();
}

#[test]
fn start_refuses_a_frame_out_of_order() {
    let (reader, writer, thread) = answering(Frame::Output(b"x".to_vec()));
    assert!(matches!(
        start(reader, writer, Choice::Open, 80, 24),
        Err(Error::Unexpected)
    ));
    thread.join().unwrap();
}

#[test]
fn start_tells_a_host_that_closes_the_connection() {
    let (reader, writer, thread) = scripted(|mut reader, writer| {
        frame::read(&mut reader).unwrap();
        drop(writer);
    });
    assert!(matches!(
        start(reader, writer, Choice::Open, 80, 24),
        Err(Error::Closed)
    ));
    thread.join().unwrap();
}

#[test]
fn next_hands_out_the_bytes_of_a_snapshot() {
    let (reader, _writer, thread) = scripted(|_reader, mut writer| {
        frame::write(&mut writer, &Frame::Snapshot(b"\x1b[2Jscreen".to_vec())).unwrap();
    });
    assert_eq!(
        next(reader).unwrap(),
        Event::Output(b"\x1b[2Jscreen".to_vec())
    );
    thread.join().unwrap();
}

#[test]
fn next_hands_out_the_bytes_of_output() {
    let (reader, _writer, thread) = scripted(|_reader, mut writer| {
        frame::write(&mut writer, &Frame::Output(b"ls\r\n".to_vec())).unwrap();
    });
    assert_eq!(next(reader).unwrap(), Event::Output(b"ls\r\n".to_vec()));
    thread.join().unwrap();
}

#[test]
fn next_skips_an_alive_between_two_output_frames() {
    let (mut reader, _writer, thread) = scripted(|_reader, mut writer| {
        frame::write(&mut writer, &Frame::Output(b"a".to_vec())).unwrap();
        frame::write(&mut writer, &Frame::Alive).unwrap();
        frame::write(&mut writer, &Frame::Output(b"b".to_vec())).unwrap();
    });
    assert_eq!(next(&mut reader).unwrap(), Event::Output(b"a".to_vec()));
    assert_eq!(next(&mut reader).unwrap(), Event::Output(b"b".to_vec()));
    thread.join().unwrap();
}

#[test]
fn next_tells_the_exit_status_of_the_shell() {
    let (reader, _writer, thread) = scripted(|_reader, mut writer| {
        frame::write(&mut writer, &Frame::Exit { status: 3 }).unwrap();
    });
    assert_eq!(next(reader).unwrap(), Event::Exit(3));
    thread.join().unwrap();
}

#[test]
fn next_passes_on_an_error_of_the_host() {
    let (reader, _writer, thread) = scripted(|_reader, mut writer| {
        frame::write(&mut writer, &Frame::Error("gone".to_owned())).unwrap();
    });
    assert!(matches!(next(reader), Err(Error::Host(message)) if message == "gone"));
    thread.join().unwrap();
}

#[test]
fn next_refuses_a_frame_out_of_order() {
    let (reader, _writer, thread) = scripted(|_reader, mut writer| {
        frame::write(&mut writer, &Frame::Sessions(Vec::new())).unwrap();
    });
    assert!(matches!(next(reader), Err(Error::Unexpected)));
    thread.join().unwrap();
}

#[test]
fn next_tells_a_host_that_closes_the_connection() {
    let (reader, _writer, thread) = scripted(|_reader, writer| drop(writer));
    thread.join().unwrap();
    assert!(matches!(next(reader), Err(Error::Closed)));
}

#[test]
fn next_passes_on_a_frame_cut_short() {
    let (listener, address) = listener();
    let thread = thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        let (channel, _) = accept(stream, &Identity::generate().unwrap(), |_| true).unwrap();
        let (_reader, mut writer) = channel.split();
        writer.write_all(&[0x84, 9, 0, 0, 0, b'a']).unwrap();
        writer.flush().unwrap();
    });
    let (channel, _) = connect(
        TcpStream::connect(address).unwrap(),
        &Identity::generate().unwrap(),
    )
    .unwrap();
    let (reader, _writer) = channel.split();
    thread.join().unwrap();
    assert!(matches!(
        next(reader),
        Err(Error::Frame(frame::Error::Truncated))
    ));
}

#[test]
fn alive_writes_an_alive_frame() {
    let (listener, address) = listener();
    let thread = thread::spawn(move || {
        let stream = listener.accept().unwrap().0;
        let (channel, _) = accept(stream, &Identity::generate().unwrap(), |_| true).unwrap();
        let (reader, _writer) = channel.split();
        frame::read(reader).unwrap()
    });
    let (channel, _) = connect(
        TcpStream::connect(address).unwrap(),
        &Identity::generate().unwrap(),
    )
    .unwrap();
    let (_reader, writer) = channel.split();
    alive(writer).unwrap();
    assert_eq!(thread.join().unwrap(), Frame::Alive);
}

#[test]
fn alive_tells_a_write_that_cannot_finish_as_a_silent_host() {
    assert!(matches!(alive(Stalled), Err(Error::Silent)));
}

#[test]
fn alive_passes_on_any_other_failure_of_the_write() {
    assert!(matches!(
        alive(Broken),
        Err(Error::Frame(frame::Error::Io(error))) if error.kind() == ErrorKind::BrokenPipe
    ));
}

#[test]
fn menu_numbers_the_sessions_and_offers_a_new_shell_last() {
    assert_eq!(
        menu(
            &Target {
                host: "box".to_owned(),
                port: 7422
            },
            &[entry(3, "vim", false), entry(8, "logs", false)]
        ),
        "Detached sessions on box:7422\r\n\r\n  1  vim\r\n  2  logs\r\n  0  a new shell\r\n\r\nPress a number to choose.\r\n"
    );
}

#[test]
fn menu_lists_at_most_nine_sessions() {
    let entries: Vec<Entry> = (0..12).map(|id| entry(id, "sh", false)).collect();
    let shown = menu(
        &Target {
            host: "box".to_owned(),
            port: 1,
        },
        &entries,
    );
    assert!(shown.contains("  9  sh\r\n"));
    assert!(!shown.contains("  10  sh"));
}

#[test]
fn menu_replaces_control_characters_of_a_title_with_spaces() {
    assert!(
        menu(
            &Target {
                host: "box".to_owned(),
                port: 1
            },
            &[entry(1, "a\u{1b}]0;x\u{7}b", false)]
        )
        .contains("  1  a ]0;x b\r\n")
    );
}

#[test]
fn zero_chooses_a_new_shell() {
    assert_eq!(choice(&[entry(5, "sh", false)], b'0'), Some(Choice::Open));
}

#[test]
fn number_chooses_the_session_on_its_line() {
    assert_eq!(
        choice(&[entry(5, "a", false), entry(7, "b", false)], b'2'),
        Some(Choice::Attach(7))
    );
}

#[test]
fn number_past_the_listed_sessions_chooses_nothing() {
    assert_eq!(choice(&[entry(5, "a", false)], b'2'), None);
}

#[test]
fn key_that_is_no_number_chooses_nothing() {
    assert_eq!(choice(&[entry(5, "a", false)], b'q'), None);
}

#[test]
fn error_of_a_changed_key_names_both_keys_and_the_host() {
    let message = Error::Changed {
        host: "box:7422".to_owned(),
        known: PublicKey([1; 32]),
        offered: PublicKey([2; 32]),
    }
    .to_string();
    assert!(message.contains("box:7422"));
    assert!(message.contains(&PublicKey([1; 32]).to_string()));
    assert!(message.contains(&PublicKey([2; 32]).to_string()));
}
