#![cfg(unix)]

use std::env;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_mux::server::{Server, Settings};
use dartel_mux::wire::{self, Ending, Message, Take};
use dartel_pty::{MODE, Starter};
use dartel_term::{Modes, Term};
use dartel_vt::Parser;

const WAIT: Duration = Duration::from_secs(10);
const COLS: u16 = 40;
const ROWS: u16 = 10;
const BORDER: char = '\u{2502}';
const LINE: char = '\u{2500}';

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

struct Host {
    directory: PathBuf,
    socket: PathBuf,
    thread: Option<JoinHandle<io::Result<()>>>,
}

struct Guest {
    stream: UnixStream,
    term: Term,
    parser: Parser,
}

fn host() -> Host {
    let directory = env::temp_dir().join(format!(
        "dartel-mux-server-test-{}-{}",
        process::id(),
        SCRATCH.fetch_add(1, Ordering::Relaxed)
    ));
    let socket = dartel_mux::socket(&directory);
    let settings = Settings {
        scrollback: 100,
        shell: Some("/bin/sh".into()),
        executable: None,
        starter: Starter::new(env!("CARGO_BIN_EXE_dartel-mux"), [MODE]),
    };
    let server = Server::bind(&socket, settings).unwrap();
    Host {
        directory,
        socket,
        thread: Some(thread::spawn(move || server.run())),
    }
}

fn status(rows: &[String]) -> &str {
    rows.last().map_or("", String::as_str)
}

fn showing(rows: &[String], text: &str) -> bool {
    rows.iter().any(|row| row.contains(text))
}

fn border(rows: &[String]) -> bool {
    rows[0].chars().nth(19) == Some(BORDER)
}

fn answered(code: &str) -> Message {
    Message::End {
        ending: Ending::Answered,
        text: code.to_owned(),
    }
}

impl Host {
    fn connect(&self, hello: &Message) -> Guest {
        let stream = UnixStream::connect(&self.socket).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        wire::write(&stream, hello).unwrap();
        Guest {
            stream,
            term: Term::new(usize::from(ROWS), usize::from(COLS), 0),
            parser: Parser::new(),
        }
    }

    fn open(&self, name: &str) -> Guest {
        self.connect(&Message::New {
            cols: COLS,
            rows: ROWS,
            name: name.to_owned(),
            directory: self.directory.clone(),
        })
    }

    fn attach(&self, name: &str) -> Guest {
        self.connect(&Message::Attach {
            cols: COLS,
            rows: ROWS,
            name: name.to_owned(),
        })
    }

    fn split(&self, key: &str) -> Guest {
        let mut guest = self.open("work");
        guest.shown("work");
        guest.input(format!("\x02{key}").as_bytes());
        guest.until(|rows| border(rows) || rows[4].starts_with(LINE));
        guest
    }

    fn history(&self) -> Guest {
        let mut guest = self.open("work");
        guest.shown("work");
        guest.type_line("seq 1 30");
        guest.until(|rows| rows.iter().any(|row| row == "30"));
        guest
    }

    fn ask(&self, message: &Message) -> (Ending, String) {
        self.connect(message).ending()
    }

    fn start(&self, name: &str, input: &str) -> (Ending, String) {
        self.ask(&Message::Open {
            cols: COLS,
            rows: ROWS,
            name: name.to_owned(),
            directory: self.directory.clone(),
            input: input.as_bytes().to_vec(),
        })
    }

    fn prompted(&self) {
        assert_eq!(
            self.start("work", ""),
            (Ending::Answered, "work".to_owned())
        );
        self.reads("$");
    }

    fn type_line(&self, line: &str) {
        let send = Message::Send {
            name: "work".to_owned(),
            bytes: format!("{line}\r").into_bytes(),
        };
        assert_eq!(self.ask(&send), (Ending::Answered, String::new()));
    }

    fn read(&self, take: Take) -> Result<String, String> {
        let guest = self.connect(&Message::Read {
            name: "work".to_owned(),
            take,
        });
        let mut text = Vec::new();
        loop {
            match wire::read(&guest.stream).unwrap() {
                Message::Output(bytes) => text.extend(bytes),
                Message::End {
                    ending: Ending::Answered,
                    ..
                } => return Ok(String::from_utf8(text).unwrap()),
                Message::End { text, .. } => return Err(text),
                message => panic!("{message:?} came instead of the text"),
            }
        }
    }

    fn reads(&self, text: &str) {
        let end = Instant::now() + WAIT;
        while !self.read(Take::Screen).unwrap().contains(text) {
            assert!(Instant::now() < end, "{text} never came");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait(&self, timeout: Option<u64>) -> Message {
        let guest = self.connect(&Message::Wait {
            name: "work".to_owned(),
            timeout,
        });
        wire::read(&guest.stream).unwrap()
    }

    fn leave(self) {
        self.type_line("exit");
        self.ended();
    }

    fn ended(mut self) {
        self.thread.take().unwrap().join().unwrap().unwrap();
        assert!(!self.socket.exists());
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

impl Guest {
    fn send(&self, message: &Message) {
        wire::write(&self.stream, message).unwrap();
    }

    fn input(&self, bytes: &[u8]) {
        self.send(&Message::Input(bytes.to_vec()));
    }

    fn type_line(&self, line: &str) {
        self.input(format!("{line}\r").as_bytes());
    }

    fn rows(&self) -> Vec<String> {
        (0..self.term.lines())
            .map(|line| {
                self.term
                    .visible_row(line)
                    .cells()
                    .iter()
                    .filter(|cell| !cell.is_spacer())
                    .map(|cell| cell.ch().unwrap_or(' '))
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    fn until(&mut self, check: impl Fn(&[String]) -> bool) -> Vec<String> {
        loop {
            let rows = self.rows();
            if check(&rows) {
                return rows;
            }
            match wire::read(&self.stream) {
                Ok(Message::Output(bytes)) => self.parser.advance(&mut self.term, &bytes),
                other => panic!("{other:?} came while the rows were {rows:?}"),
            }
        }
    }

    fn shown(&mut self, name: &str) -> Vec<String> {
        let line = format!("[{name}] 0:sh*");
        self.until(|rows| status(rows) == line)
    }

    fn ending(&mut self) -> (Ending, String) {
        loop {
            match wire::read(&self.stream).unwrap() {
                Message::Output(bytes) => self.parser.advance(&mut self.term, &bytes),
                Message::End { ending, text } => return (ending, text),
                message => panic!("{message:?} came before the end"),
            }
        }
    }

    fn leave_split(mut self) {
        self.type_line("exit");
        self.until(|rows| !showing(rows, "\u{2502}") && !showing(rows, "\u{2500}"));
        self.exit("work");
    }

    fn exit(mut self, name: &str) {
        self.type_line("exit");
        assert_eq!(
            self.ending(),
            (Ending::Exited, format!("session {name} exited"))
        );
    }
}

#[test]
fn a_new_session_runs_a_shell_and_ends_with_it() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.type_line("echo mux$((1+1))");
    guest.until(|rows| showing(rows, "mux2"));
    guest.exit("work");
    host.ended();
}

#[test]
fn a_shell_in_a_session_has_the_socket_and_no_dartel_session() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.type_line("[ -S \"$DARTEL_MUX\" ] && echo socket$((2+3))");
    guest.until(|rows| showing(rows, "socket5"));
    guest.type_line("echo ${DARTEL_SESSION-unset}x");
    guest.until(|rows| showing(rows, "unsetx"));
    guest.exit("work");
    host.ended();
}

#[test]
fn an_unnamed_session_takes_the_lowest_free_number() {
    let host = host();
    let mut first = host.open("");
    first.shown("0");
    let mut second = host.open("");
    second.shown("1");
    second.exit("1");
    first.exit("0");
    host.ended();
}

#[test]
fn a_taken_name_is_refused() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    assert_eq!(
        host.open("work").ending(),
        (
            Ending::Refused,
            "a session is already named work".to_owned()
        )
    );
    guest.exit("work");
    host.ended();
}

#[test]
fn detach_leaves_the_session_running_for_attach() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.input(b"\x02d");
    assert_eq!(
        guest.ending(),
        (Ending::Detached, "detached from session work".to_owned())
    );
    assert_eq!(
        host.ask(&Message::List),
        (Ending::Answered, "work: 1 window\n".to_owned())
    );
    let mut guest = host.attach("");
    guest.shown("work");
    guest.type_line("echo back$((2+2))");
    guest.until(|rows| showing(rows, "back4"));
    guest.exit("work");
    host.ended();
}

#[test]
fn attaching_in_a_second_terminal_detaches_the_first() {
    let host = host();
    let mut first = host.open("work");
    first.shown("work");
    let mut second = host.attach("work");
    assert_eq!(
        first.ending(),
        (Ending::Detached, "detached from session work".to_owned())
    );
    second.shown("work");
    second.exit("work");
    host.ended();
}

#[test]
fn list_marks_the_session_that_a_terminal_shows() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    assert_eq!(
        host.ask(&Message::List),
        (Ending::Answered, "work: 1 window (attached)\n".to_owned())
    );
    guest.exit("work");
    host.ended();
}

#[test]
fn a_missing_session_is_refused() {
    let host = host();
    let attach = |name: &str| host.attach(name).ending();
    assert_eq!(
        attach("nothing"),
        (Ending::Refused, "no session is named nothing".to_owned())
    );
    assert_eq!(attach(""), (Ending::Refused, "no session runs".to_owned()));
    let kill = Message::Kill {
        name: "nothing".to_owned(),
    };
    assert_eq!(
        host.ask(&kill),
        (Ending::Refused, "no session is named nothing".to_owned())
    );
}

#[test]
fn kill_ends_the_session_and_its_terminal() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    let kill = Message::Kill {
        name: "work".to_owned(),
    };
    assert_eq!(host.ask(&kill), (Ending::Answered, String::new()));
    assert_eq!(
        guest.ending(),
        (Ending::Exited, "session work was killed".to_owned())
    );
    host.ended();
}

#[test]
fn a_split_puts_a_border_between_two_panes_until_one_exits() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.input(b"\x02%");
    guest.until(border);
    guest.type_line("exit");
    guest.until(|rows| !border(rows));
    guest.exit("work");
    host.ended();
}

#[test]
fn a_new_window_shows_in_the_status_line() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.input(b"\x02c");
    guest.until(|rows| status(rows) == "[work] 0:sh 1:sh*");
    guest.input(b"\x020");
    guest.until(|rows| status(rows) == "[work] 0:sh* 1:sh");
    guest.type_line("exit");
    guest.shown("work");
    guest.exit("work");
    host.ended();
}

#[test]
fn a_resize_moves_the_status_line() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.send(&Message::Resize { cols: 30, rows: 8 });
    let rows = guest.until(|rows| rows[7] == "[work] 0:sh*");
    assert_eq!(rows[9], "");
    guest.exit("work");
    host.ended();
}

#[test]
fn scroll_mode_shows_the_offset_in_the_history() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.type_line("seq 1 30");
    guest.until(|rows| rows.iter().any(|row| row == "30"));
    guest.input(b"\x02[");
    guest.until(|rows| status(rows).contains("[0/"));
    guest.input(b"k");
    guest.until(|rows| status(rows).contains("[1/"));
    guest.input(b"q");
    guest.shown("work");
    guest.exit("work");
    host.ended();
}

#[test]
fn a_click_selects_the_pane_under_it() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x1b[<0;3;2M\x1b[<0;3;2m");
    guest.type_line("echo left$((1+1))");
    guest.until(|rows| rows.iter().any(|row| row.starts_with("left2")));
    guest.leave_split();
    host.ended();
}

#[test]
fn a_click_on_the_status_line_keeps_the_pane() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x1b[<0;3;10M\x1b[<0;3;10m");
    guest.type_line("echo same$((1+1))");
    guest.until(|rows| rows.iter().any(|row| row.ends_with("\u{2502}same2")));
    guest.leave_split();
    host.ended();
}

#[test]
fn a_click_on_another_pane_leaves_scroll_mode() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x02[");
    guest.until(|rows| status(rows).contains("[0/"));
    guest.input(b"\x1b[<0;3;2M\x1b[<0;3;2m");
    guest.until(|rows| !status(rows).contains("[0/"));
    guest.type_line("echo left$((1+1))");
    guest.until(|rows| rows.iter().any(|row| row.starts_with("left2")));
    guest.leave_split();
    host.ended();
}

#[test]
fn a_drag_moves_the_border_and_resizes_the_panes() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x1b[<0;20;1M\x1b[<32;11;1M\x1b[<0;11;1m");
    guest.until(|rows| rows[0].chars().nth(10) == Some(BORDER));
    guest.type_line("stty size");
    guest.until(|rows| showing(rows, "9 29"));
    guest.leave_split();
    host.ended();
}

#[test]
fn a_drag_moves_the_border_between_stacked_panes() {
    let host = host();
    let mut guest = host.split("\"");
    guest.input(b"\x1b[<0;3;5M\x1b[<32;3;3M\x1b[<0;3;3m");
    guest.until(|rows| rows[2].starts_with(LINE));
    guest.leave_split();
    host.ended();
}

#[test]
fn a_drag_after_the_button_went_up_moves_nothing() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x1b[<0;20;1M\x1b[<0;20;1m\x1b[<32;11;1M");
    guest.type_line("echo same$((1+1))");
    guest.until(|rows| showing(rows, "same2") && border(rows));
    guest.leave_split();
    host.ended();
}

#[test]
fn another_button_does_not_take_the_border() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x1b[<2;20;1M\x1b[<34;11;1M\x1b[<2;11;1m");
    guest.type_line("echo same$((1+1))");
    guest.until(|rows| showing(rows, "same2") && border(rows));
    guest.leave_split();
    host.ended();
}

#[test]
fn ctrl_and_alt_with_an_arrow_move_the_border() {
    let host = host();
    let mut guest = host.split("%");
    guest.input(b"\x02\x1b[1;5D\x1b[1;3D");
    guest.until(|rows| rows[0].chars().nth(13) == Some(BORDER));
    guest.input(b"\x02\x1b[1;3C");
    guest.until(|rows| rows[0].chars().nth(18) == Some(BORDER));
    guest.leave_split();
    host.ended();
}

#[test]
fn ctrl_with_an_arrow_moves_the_border_between_stacked_panes() {
    let host = host();
    let mut guest = host.split("\"");
    guest.input(b"\x02\x1b[1;5A\x1b[1;5A");
    guest.until(|rows| rows[2].starts_with(LINE));
    guest.input(b"\x02\x1b[1;5B");
    guest.until(|rows| rows[3].starts_with(LINE));
    guest.leave_split();
    host.ended();
}

#[test]
fn a_border_key_without_a_border_moves_nothing() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.input(b"\x02\x1b[1;5D");
    guest.type_line("stty size");
    guest.until(|rows| showing(rows, "9 40"));
    guest.exit("work");
    host.ended();
}

#[test]
fn the_wheel_scrolls_the_history_until_a_key_is_typed() {
    let host = host();
    let mut guest = host.history();
    guest.input(b"\x1b[<64;3;3M\x1b[<64;3;3M");
    guest.until(|rows| status(rows).contains("[2/"));
    guest.input(b"\x1b[<65;3;3M");
    guest.until(|rows| status(rows).contains("[1/"));
    guest.type_line("echo typed$((1+1))");
    guest.until(|rows| showing(rows, "typed2") && status(rows) == "[work] 0:sh*");
    guest.exit("work");
    host.ended();
}

#[test]
fn a_focus_report_keeps_the_place_in_the_history() {
    let host = host();
    let mut guest = host.history();
    guest.input(b"\x1b[<64;3;3M");
    guest.until(|rows| status(rows).contains("[1/"));
    guest.input(b"\x1b[I");
    guest.input(b"\x1b[<64;3;3M");
    guest.until(|rows| status(rows).contains("[2/"));
    guest.input(b"\x15");
    guest.shown("work");
    guest.exit("work");
    host.ended();
}

#[test]
fn the_wheel_scrolls_in_scroll_mode_over_a_program_with_the_mouse() {
    let host = host();
    let mut guest = host.history();
    guest.type_line("printf '\\033[?1000hready%s\\n' 2");
    guest.until(|rows| showing(rows, "ready2"));
    guest.input(b"\x02[");
    guest.until(|rows| status(rows).contains("[0/"));
    guest.input(b"\x1b[<0;3;3M\x1b[<0;3;3m\x1b[<64;3;3M");
    guest.until(|rows| status(rows).contains("[1/"));
    guest.input(b"q");
    guest.shown("work");
    guest.exit("work");
    host.ended();
}

#[test]
fn detach_returns_a_scrolled_pane_to_its_end() {
    let host = host();
    let mut guest = host.history();
    guest.input(b"\x1b[<64;3;3M");
    guest.until(|rows| status(rows).contains("[1/"));
    guest.input(b"\x02d");
    assert_eq!(guest.ending().0, Ending::Detached);
    let mut guest = host.attach("work");
    guest.shown("work");
    guest.exit("work");
    host.ended();
}

#[test]
fn the_mouse_reaches_a_program_that_asked_for_it() {
    let host = host();
    let mut guest = host.split("\"");
    guest.type_line("printf '\\033[?1000h\\033[?1006hready%s\\n' 2; cat -v");
    guest.until(|rows| showing(rows, "ready2"));
    guest.input(b"\x1b[<0;3;7M\x1b[<0;3;7m\r");
    guest.until(|rows| showing(rows, "^[[<0;3;2M^[[<0;3;2m"));
    guest.input(b"\x04");
    guest.leave_split();
    host.ended();
}

#[test]
fn the_wheel_sends_arrow_keys_in_the_alternate_screen() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.type_line("printf '\\033[?1049h\\033[Hready%s\\n' 2; cat -v");
    guest.until(|rows| showing(rows, "ready2"));
    guest.input(b"\x1b[<64;3;3M\r");
    guest.until(|rows| showing(rows, "^[[A"));
    guest.input(b"\x04");
    guest.exit("work");
    host.ended();
}

#[test]
fn the_terminal_reports_every_motion_while_a_pane_wants_it() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    assert!(!guest.term.modes().contains(Modes::MOUSE_MOTION));
    guest.type_line("printf '\\033[?1003hready%s\\n' 2");
    guest.until(|rows| showing(rows, "ready2"));
    assert!(guest.term.modes().contains(Modes::MOUSE_MOTION));
    guest.exit("work");
    host.ended();
}

#[test]
fn a_link_of_a_pane_reaches_the_terminal() {
    let host = host();
    let mut guest = host.open("work");
    guest.shown("work");
    guest.type_line("printf '\\033]8;;https://a.example/\\033\\\\link%s\\033]8;;\\033\\\\\\n' 2");
    let rows = guest.until(|rows| showing(rows, "link2"));
    let line = rows.iter().position(|row| row.contains("link2")).unwrap();
    let column = rows[line].find("link2").unwrap();
    let style = guest.term.visible_row(line).cells()[column].style();
    assert_eq!(
        guest.term.link(guest.term.style(style).link),
        Some("https://a.example/")
    );
    guest.exit("work");
    host.ended();
}

#[test]
fn open_starts_a_session_that_no_terminal_shows() {
    let host = host();
    host.prompted();
    assert_eq!(
        host.ask(&Message::List),
        (Ending::Answered, "work: 1 window\n".to_owned())
    );
    host.leave();
}

#[test]
fn open_without_a_name_answers_the_lowest_free_number() {
    let host = host();
    assert_eq!(host.start("", ""), (Ending::Answered, "0".to_owned()));
    assert_eq!(host.start("", ""), (Ending::Answered, "1".to_owned()));
}

#[test]
fn open_refuses_a_taken_name() {
    let host = host();
    host.prompted();
    assert_eq!(
        host.start("work", ""),
        (
            Ending::Refused,
            "a session is already named work".to_owned()
        )
    );
    host.leave();
}

#[test]
fn open_types_its_command() {
    let host = host();
    host.start("work", "echo mux$((1+1))\r");
    host.reads("mux2");
    host.leave();
}

#[test]
fn attach_shows_a_session_that_open_started() {
    let host = host();
    host.prompted();
    host.type_line("echo mux$((1+1))");
    let mut guest = host.attach("work");
    guest.until(|rows| showing(rows, "mux2"));
    guest.exit("work");
    host.ended();
}

#[test]
fn read_reaches_into_the_history() {
    let host = host();
    host.prompted();
    host.type_line("seq 1 30; echo end$((1+1))");
    host.reads("end2");
    let lines = |text: String| text.lines().any(|line| line == "2");
    assert!(!lines(host.read(Take::Screen).unwrap()));
    assert!(lines(host.read(Take::Lines(40)).unwrap()));
    host.leave();
}

#[test]
fn read_of_no_lines_answers_nothing() {
    let host = host();
    host.prompted();
    assert_eq!(host.read(Take::Lines(0)), Ok(String::new()));
    host.leave();
}

#[test]
fn read_answers_the_output_between_the_marks_of_a_command() {
    let host = host();
    host.prompted();
    host.type_line(
        r"printf '\033]133;C\007one\ntwo\n\033]133;D;0\007\033]133;A\007'; echo end$((1+1))",
    );
    host.reads("end2");
    assert_eq!(host.read(Take::Output), Ok("one\ntwo\n".to_owned()));
    host.leave();
}

#[test]
fn read_refuses_the_output_of_a_shell_without_marks() {
    let host = host();
    host.prompted();
    assert_eq!(
        host.read(Take::Output),
        Err("session work has no command output".to_owned())
    );
    host.leave();
}

#[test]
fn a_missing_session_is_neither_read_nor_typed_into_nor_waited_for() {
    let host = host();
    let name = || "nothing".to_owned();
    for message in [
        Message::Read {
            name: name(),
            take: Take::Screen,
        },
        Message::Send {
            name: name(),
            bytes: b"ls\r".to_vec(),
        },
        Message::Wait {
            name: name(),
            timeout: None,
        },
    ] {
        assert_eq!(
            host.ask(&message),
            (Ending::Refused, "no session is named nothing".to_owned())
        );
    }
}

#[test]
fn wait_after_a_send_ends_with_the_command() {
    let host = host();
    host.prompted();
    host.type_line("sleep 2; : > finished");
    assert_eq!(host.wait(None), answered(""));
    assert!(host.directory.join("finished").exists());
    host.leave();
}

#[test]
fn wait_answers_the_status_that_the_shell_reported() {
    let host = host();
    host.prompted();
    host.type_line(r"printf '\033]133;C\007'; sleep 2; printf '\033]133;D;7\007'");
    assert_eq!(host.wait(None), answered("7\n"));
    host.leave();
}

#[test]
fn wait_that_reaches_its_timeout_expires() {
    let host = host();
    host.prompted();
    host.type_line("sleep 30");
    assert_eq!(host.wait(Some(200)), Message::Expired);
}

#[test]
fn wait_answers_the_exit_status_of_a_shell_that_ends() {
    let host = host();
    host.prompted();
    host.type_line("sleep 2; exit 3");
    assert_eq!(host.wait(None), answered("3\n"));
    host.ended();
}

#[test]
fn kill_refuses_a_wait_for_the_session() {
    let host = host();
    host.prompted();
    host.type_line("sleep 30");
    let mut waiting = host.connect(&Message::Wait {
        name: "work".to_owned(),
        timeout: None,
    });
    thread::sleep(Duration::from_millis(500));
    let kill = Message::Kill {
        name: "work".to_owned(),
    };
    assert_eq!(host.ask(&kill), (Ending::Answered, String::new()));
    assert_eq!(
        waiting.ending(),
        (Ending::Refused, "session work was killed".to_owned())
    );
    host.ended();
}

#[test]
fn a_first_message_that_is_no_hello_closes_the_connection() {
    let host = host();
    let guest = host.connect(&Message::Input(b"x".to_vec()));
    assert_eq!(
        wire::read(&guest.stream).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
}
