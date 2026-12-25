#![cfg(unix)]

use std::env;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_pty::{HELPER, Starter};
use dartel_remote::frame::{self, Entry, Frame};
use dartel_remote::keys::{self, Identity};
use dartel_remote::server::{HANDSHAKES, Server, Settings, Stopper};
use dartel_remote::transport::{self, ALIVE, Error, Reader, SILENCE, Writer};
use dartel_term::Term;
use dartel_vt::Parser;

const WAIT: Duration = Duration::from_secs(10);
const COLS: u16 = 80;
const ROWS: u16 = 24;
const BEAT: Duration = Duration::from_millis(50);
const QUIET: Duration = Duration::from_millis(300);

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

struct Host {
    address: SocketAddr,
    directory: PathBuf,
    stopper: Stopper,
    thread: Option<JoinHandle<io::Result<()>>>,
}

struct Guest {
    reader: Reader,
    writer: Writer,
}

struct Screen {
    term: Term,
    parser: Parser,
}

fn scratch() -> PathBuf {
    let directory = env::temp_dir().join(format!(
        "dartel-server-test-{}-{}",
        process::id(),
        SCRATCH.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn host(handshakes: usize) -> Host {
    host_with(|settings| settings.handshakes = handshakes)
}

fn starter() -> Starter {
    Starter::new(
        "/bin/sh",
        [
            OsString::from("-c"),
            "exec \"$0\" --exact starts_the_program_of_another_test -- \"$@\" >/dev/null".into(),
            env::current_exe().unwrap().into_os_string(),
            HELPER.into(),
        ],
    )
}

fn quick() -> Host {
    host_with(|settings| {
        settings.alive = BEAT;
        settings.silence = QUIET;
    })
}

fn host_with(change: impl FnOnce(&mut Settings)) -> Host {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let directory = scratch();
    let mut settings = Settings {
        authorized: directory.join(keys::AUTHORIZED),
        scrollback: 1000,
        shell: Some("/bin/sh".into()),
        starter: starter(),
        handshakes: HANDSHAKES,
        alive: ALIVE,
        silence: SILENCE,
    };
    change(&mut settings);
    let server = Server::new(listener, Identity::generate().unwrap(), settings);
    let stopper = server.stopper().unwrap();
    Host {
        address,
        directory,
        stopper,
        thread: Some(thread::spawn(move || server.run())),
    }
}

fn started() -> Host {
    host(HANDSHAKES)
}

impl Host {
    fn stop(&mut self) -> io::Result<()> {
        self.stopper.stop();
        self.thread.take().unwrap().join().unwrap()
    }

    fn connect(&self, identity: &Identity) -> Result<Guest, Error> {
        let stream = TcpStream::connect(self.address).unwrap();
        let spare = stream.try_clone().unwrap();
        let (channel, _) = transport::connect(stream, identity)?;
        spare.set_read_timeout(Some(WAIT)).unwrap();
        let (reader, writer) = channel.split();
        Ok(Guest { reader, writer })
    }

    fn guest(&self) -> Guest {
        let identity = Identity::generate().unwrap();
        keys::authorize(&self.directory, &identity.public, "").unwrap();
        self.connect(&identity).unwrap()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            self.stopper.stop();
            let _ = thread.join();
        }
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes
        .windows(text.len())
        .any(|window| window == text.as_bytes())
}

impl Screen {
    fn rows(&self) -> Vec<String> {
        self.term
            .grid()
            .rows()
            .map(|line| {
                line.row()
                    .cells()
                    .iter()
                    .filter_map(|cell| cell.ch())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }
}

impl Guest {
    fn send(&mut self, frame: &Frame) {
        frame::write(&mut self.writer, frame).unwrap();
    }

    fn receive_any(&mut self) -> Frame {
        frame::read(&mut self.reader).unwrap()
    }

    fn receive(&mut self) -> Frame {
        loop {
            match self.receive_any() {
                Frame::Alive => {}
                frame => return frame,
            }
        }
    }

    fn type_line(&mut self, line: &str) {
        self.send(&Frame::Input(format!("{line}\n").into_bytes()));
    }

    fn list(&mut self) -> Vec<Entry> {
        self.send(&Frame::List);
        loop {
            match self.receive() {
                Frame::Sessions(entries) => return entries,
                Frame::Output(_) => {}
                frame => panic!("unexpected frame {frame:?}"),
            }
        }
    }

    fn list_until(&mut self, check: impl Fn(&[Entry]) -> bool) -> Vec<Entry> {
        let end = Instant::now() + WAIT;
        loop {
            let entries = self.list();
            if check(&entries) {
                return entries;
            }
            assert!(Instant::now() < end, "the sessions stay {entries:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn attached(&mut self, cols: u16, rows: u16) -> (u64, Screen) {
        let Frame::Attached { id } = self.receive() else {
            panic!("the host did not answer with Attached");
        };
        let Frame::Snapshot(bytes) = self.receive() else {
            panic!("the host did not send the snapshot after Attached");
        };
        let mut screen = Screen {
            term: Term::new(usize::from(rows), usize::from(cols), 1000),
            parser: Parser::new(),
        };
        screen.parser.advance(&mut screen.term, &bytes);
        (id, screen)
    }

    fn open(&mut self) -> u64 {
        self.send(&Frame::Open {
            cols: COLS,
            rows: ROWS,
        });
        self.attached(COLS, ROWS).0
    }

    fn output_until(&mut self, text: &str) -> Vec<u8> {
        let mut output = Vec::new();
        while !holds(&output, text) {
            match self.receive() {
                Frame::Output(bytes) => output.extend_from_slice(&bytes),
                frame => panic!("unexpected frame {frame:?}"),
            }
        }
        output
    }

    fn row_until(&mut self, screen: &mut Screen, start: &str, end: &str) -> String {
        loop {
            if let Some(row) = screen
                .rows()
                .into_iter()
                .find(|row| row.starts_with(start) && row.ends_with(end))
            {
                return row;
            }
            match self.receive() {
                Frame::Output(bytes) => screen.parser.advance(&mut screen.term, &bytes),
                frame => panic!("unexpected frame {frame:?}"),
            }
        }
    }

    fn exit(&mut self) -> i32 {
        loop {
            match self.receive() {
                Frame::Exit { status } => return status,
                Frame::Output(_) => {}
                frame => panic!("unexpected frame {frame:?}"),
            }
        }
    }

    fn error(&mut self) -> String {
        match self.receive() {
            Frame::Error(message) => message,
            frame => panic!("unexpected frame {frame:?}"),
        }
    }
}

fn fifo(directory: &Path, name: &str) -> PathBuf {
    let path = directory.join(name);
    assert!(
        Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    path
}

fn feed(path: &Path) {
    feed_within(path, WAIT);
}

fn feed_within(path: &Path, wait: Duration) {
    let (sent, done) = mpsc::channel();
    let path = path.to_owned();
    thread::spawn(move || {
        let _ = sent.send(
            OpenOptions::new()
                .write(true)
                .open(&path)
                .and_then(|mut file| file.write_all(b"go\n"))
                .is_ok(),
        );
    });
    assert!(done.recv_timeout(wait).unwrap());
}

fn reply_while_detached(size: (u16, u16), query: &str, count: usize) -> String {
    let host = started();
    let mut guest = host.guest();
    let first = fifo(&host.directory, "first");
    let second = fifo(&host.directory, "second");
    let id = guest.open();
    let (cols, rows) = size;
    guest.send(&Frame::Resize { cols, rows });
    guest.type_line(&format!(
        "stty -icanon -echo; read a < {}; printf '{query}'; r=$(dd bs=1 count={count} 2>/dev/null); read b < {}; echo \"reply ${{r#?}}.\"",
        first.display(),
        second.display()
    ));
    guest.send(&Frame::Detach);
    guest.list();
    feed(&first);
    feed(&second);
    guest.send(&Frame::Attach { id, cols, rows });
    let (_, mut screen) = guest.attached(cols, rows);
    guest.row_until(&mut screen, "reply [", ".")
}

#[test]
fn starts_the_program_of_another_test() {
    if env::args_os()
        .next_back()
        .is_some_and(|last| last == HELPER)
    {
        process::exit(dartel_pty::start().into());
    }
}

#[test]
fn guest_with_an_unauthorized_key_is_refused() {
    let host = started();
    assert!(matches!(
        host.connect(&Identity::generate().unwrap()),
        Err(Error::Refused)
    ));
}

#[test]
fn authorized_keys_file_is_read_again_for_each_connection() {
    let host = started();
    let identity = Identity::generate().unwrap();
    assert!(host.connect(&identity).is_err());
    keys::authorize(&host.directory, &identity.public, "").unwrap();
    assert!(host.connect(&identity).is_ok());
}

#[test]
fn connection_over_the_handshake_limit_is_closed_at_once() {
    let host = host(2);
    let _first = TcpStream::connect(host.address).unwrap();
    let _second = TcpStream::connect(host.address).unwrap();
    let mut third = TcpStream::connect(host.address).unwrap();
    third.set_read_timeout(Some(WAIT)).unwrap();
    assert!(match third.read(&mut [0]) {
        Ok(count) => count == 0,
        Err(error) => error.kind() == ErrorKind::ConnectionReset,
    });
}

#[test]
fn list_of_an_empty_table_is_empty() {
    let host = started();
    assert_eq!(host.guest().list(), Vec::new());
}

#[test]
fn open_answers_with_attached_and_a_snapshot() {
    let host = started();
    assert_eq!(host.guest().open(), 1);
}

#[test]
fn open_lists_the_new_session_as_attached() {
    let host = started();
    let mut guest = host.guest();
    let id = guest.open();
    assert!(matches!(
        guest.list().as_slice(),
        [Entry { id: listed, attached: true, .. }] if *listed == id
    ));
}

#[test]
fn input_reaches_the_shell_and_its_output_comes_back() {
    let host = started();
    let mut guest = host.guest();
    guest.open();
    guest.type_line("echo $((6 * 7))");
    assert!(holds(&guest.output_until("42"), "42"));
}

#[test]
fn resize_reaches_the_pty() {
    let host = started();
    let mut guest = host.guest();
    guest.open();
    guest.send(&Frame::Resize {
        cols: 100,
        rows: 30,
    });
    guest.type_line("stty size");
    assert!(holds(&guest.output_until("30 100"), "30 100"));
}

#[test]
fn resize_reaches_the_term_of_the_host() {
    assert_eq!(
        reply_while_detached((100, 30), "\\033[18t", 11),
        "reply [8;30;100t."
    );
}

#[test]
fn reply_of_the_host_term_reaches_the_shell_while_detached() {
    assert_eq!(
        reply_while_detached((COLS, ROWS), "\\033[5n", 4),
        "reply [0n."
    );
}

#[test]
fn attach_sends_the_snapshot_before_live_output() {
    let host = started();
    let mut guest = host.guest();
    let id = guest.open();
    guest.type_line("echo fir\"\"st");
    guest.output_until("first\r\n");
    guest.send(&Frame::Detach);
    guest.list();
    guest.send(&Frame::Attach {
        id,
        cols: COLS,
        rows: ROWS,
    });
    let (_, screen) = guest.attached(COLS, ROWS);
    guest.type_line("echo sec\"\"ond");
    guest.output_until("second\r\n");
    assert!(screen.rows().iter().any(|row| row == "first"));
}

#[test]
fn attach_to_a_session_with_a_guest_is_refused() {
    let host = started();
    let mut guest = host.guest();
    let id = guest.open();
    let mut other = host.guest();
    other.send(&Frame::Attach {
        id,
        cols: COLS,
        rows: ROWS,
    });
    assert_eq!(
        other.error(),
        format!("the session {id} already has a guest")
    );
}

#[test]
fn attach_to_an_unknown_session_is_refused() {
    let host = started();
    let mut guest = host.guest();
    guest.send(&Frame::Attach {
        id: 7,
        cols: COLS,
        rows: ROWS,
    });
    assert_eq!(guest.error(), "no session has the id 7");
}

#[test]
fn attach_to_a_session_whose_snapshot_is_over_the_limit_is_refused() {
    let host = started();
    let mut guest = host.guest();
    let start = fifo(&host.directory, "start");
    let done = fifo(&host.directory, "done");
    let lines = host.directory.join("lines");
    let line = [
        "\x1b[38;2;1;2;3;48;2;4;5;6mA\x1b[38;2;7;8;9;48;2;10;11;12mB".repeat(500),
        "\x1b[0m\r\n".to_owned(),
    ]
    .concat();
    fs::write(&lines, line.repeat(700)).unwrap();
    guest.send(&Frame::Open {
        cols: 1000,
        rows: 50,
    });
    let (id, _) = guest.attached(1000, 50);
    guest.type_line(&format!(
        "read a < {}; cat {}; read b < {}",
        start.display(),
        lines.display(),
        done.display()
    ));
    guest.send(&Frame::Detach);
    guest.list();
    feed(&start);
    feed_within(&done, Duration::from_secs(120));
    guest.send(&Frame::Attach {
        id,
        cols: 1000,
        rows: 50,
    });
    assert_eq!(
        guest.error(),
        format!("the snapshot of the session {id} is longer than 16777216 bytes")
    );
}

#[test]
fn kill_ends_the_session_of_the_attached_guest() {
    let host = host_with(|settings| settings.shell = Some("/bin/cat".into()));
    let mut guest = host.guest();
    let id = guest.open();
    host.guest().send(&Frame::Kill { id });
    guest.exit();
    assert_eq!(guest.list(), Vec::new());
}

#[test]
fn kill_of_an_unknown_session_is_refused() {
    let host = started();
    let mut guest = host.guest();
    guest.send(&Frame::Kill { id: 7 });
    assert_eq!(guest.error(), "no session has the id 7");
}

#[test]
fn shell_exit_while_attached_sends_its_status() {
    let host = started();
    let mut guest = host.guest();
    guest.open();
    guest.type_line("exit 3");
    assert_eq!(guest.exit(), 3);
}

#[test]
fn shell_exit_while_attached_removes_the_session() {
    let host = started();
    let mut guest = host.guest();
    guest.open();
    guest.type_line("exit 3");
    guest.exit();
    assert_eq!(guest.list(), Vec::new());
}

#[test]
fn shell_exit_while_detached_removes_the_session() {
    let host = started();
    let mut guest = host.guest();
    let gate = fifo(&host.directory, "gate");
    guest.open();
    guest.type_line(&format!("read a < {}; exit", gate.display()));
    guest.send(&Frame::Detach);
    guest.list();
    feed(&gate);
    assert_eq!(guest.list_until(<[Entry]>::is_empty), Vec::new());
}

#[test]
fn dropped_connection_leaves_the_session_detached() {
    let host = started();
    let id = host.guest().open();
    let mut other = host.guest();
    other.list_until(|entries| {
        matches!(
            entries,
            [Entry {
                attached: false,
                ..
            }]
        )
    });
    other.send(&Frame::Attach {
        id,
        cols: COLS,
        rows: ROWS,
    });
    assert_eq!(other.attached(COLS, ROWS).0, id);
}

#[test]
fn frame_that_the_host_sends_is_answered_with_an_error() {
    let host = started();
    let mut guest = host.guest();
    guest.send(&Frame::Output(Vec::new()));
    assert_eq!(guest.error(), "the host takes no frame that the host sends");
}

#[test]
fn stop_returns_from_run() {
    let mut host = started();
    assert!(host.stop().is_ok());
}

#[test]
fn stop_closes_the_connections_of_guests() {
    let mut host = started();
    let mut guest = host.guest();
    guest.open();
    host.stop().unwrap();
    let error = loop {
        if let Err(error) = frame::read(&mut guest.reader) {
            break error;
        }
    };
    assert!(!matches!(
        error,
        frame::Error::Io(ref error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
    ));
}

#[test]
fn host_sends_alive_on_an_idle_connection() {
    let host = quick();
    assert_eq!(host.guest().receive_any(), Frame::Alive);
}

#[test]
fn silent_guest_is_dropped_and_its_session_can_be_attached_again() {
    let host = quick();
    let mut silent = host.guest();
    let id = silent.open();
    let error = loop {
        if let Err(error) = frame::read(&mut silent.reader) {
            break error;
        }
    };
    assert!(!matches!(
        error,
        frame::Error::Io(ref error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
    ));
    let mut other = host.guest();
    assert!(matches!(
        other.list().as_slice(),
        [Entry {
            attached: false,
            ..
        }]
    ));
    other.send(&Frame::Attach {
        id,
        cols: COLS,
        rows: ROWS,
    });
    assert_eq!(other.attached(COLS, ROWS).0, id);
}

#[test]
fn guest_that_sends_alive_stays_attached_past_the_silence() {
    let host = quick();
    let mut guest = host.guest();
    guest.open();
    let end = Instant::now() + QUIET * 2;
    while Instant::now() < end {
        guest.send(&Frame::Alive);
        thread::sleep(BEAT);
    }
    assert!(matches!(
        guest.list().as_slice(),
        [Entry { attached: true, .. }]
    ));
}

#[test]
fn guest_that_stops_reading_is_dropped_and_the_session_keeps_its_later_output() {
    let host = quick();
    let mut stalled = host.guest();
    let start = fifo(&host.directory, "start");
    let later = fifo(&host.directory, "later");
    let done = fifo(&host.directory, "done");
    let lines = host.directory.join("lines");
    fs::write(
        &lines,
        ["\x1b[?7l", &"x".repeat(8 << 20), "\x1b[?7h\r\n"].concat(),
    )
    .unwrap();
    let id = stalled.open();
    stalled.type_line(&format!(
        "read a < {}; cat {}; read b < {}; echo la\"\"ter; read c < {}",
        start.display(),
        lines.display(),
        later.display(),
        done.display()
    ));
    let Guest { reader, mut writer } = stalled;
    thread::spawn(move || {
        while frame::write(&mut writer, &Frame::Alive).is_ok() {
            thread::sleep(BEAT);
        }
    });
    feed(&start);
    host.guest().list_until(|entries| {
        matches!(
            entries,
            [Entry {
                attached: false,
                ..
            }]
        )
    });
    feed_within(&later, Duration::from_secs(120));
    feed(&done);
    let mut other = host.guest();
    other.send(&Frame::Attach {
        id,
        cols: COLS,
        rows: ROWS,
    });
    let (_, screen) = other.attached(COLS, ROWS);
    drop(reader);
    assert!(screen.rows().iter().any(|row| row == "later"));
}
