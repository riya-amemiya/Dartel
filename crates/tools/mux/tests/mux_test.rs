#![cfg(unix)]

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use dartel_mux::server::{Server, Settings};
use dartel_mux::wire::Take;
use dartel_mux::{Error, HELP, NAME, Outcome, Place, Request, SCROLLBACK, alone, directory, help};
use dartel_pty::{MODE, Starter};
use dartel_tty::Tty;
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

const WAIT: Duration = Duration::from_secs(10);

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

fn scratch() -> PathBuf {
    let directory = env::temp_dir().join(format!(
        "dartel-mux-test-{}-{}",
        process::id(),
        SCRATCH.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn starter() -> Starter {
    Starter::new(env!("CARGO_BIN_EXE_dartel-mux"), [MODE])
}

fn place(directory: &Path) -> Place {
    Place {
        directory: directory.to_path_buf(),
        scrollback: 100,
        executable: None,
        starter: starter(),
        here: directory.to_path_buf(),
        nested: false,
    }
}

fn serve(directory: &Path) -> JoinHandle<io::Result<()>> {
    let settings = Settings {
        scrollback: 100,
        shell: Some("/bin/sh".into()),
        executable: None,
        starter: starter(),
    };
    let server = Server::bind(&dartel_mux::socket(directory), settings).unwrap();
    thread::spawn(move || server.run())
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

fn no_server() -> Command {
    Command::new("false")
}

fn no_terminal() -> io::Result<Tty> {
    Err(io::Error::other("no terminal"))
}

fn run(
    words: &[&str],
    directory: &Path,
    open: impl FnOnce() -> io::Result<Tty>,
) -> Result<Vec<u8>, Error> {
    let mut output = Vec::new();
    dartel_mux::run(words, &place(directory), no_server, open, &mut output)?;
    Ok(output)
}

fn told(words: &[&str], directory: &Path) -> String {
    String::from_utf8(run(words, directory, no_terminal).unwrap()).unwrap()
}

fn reads(directory: &Path, text: &str) {
    let end = Instant::now() + WAIT;
    while !told(&["read", "work"], directory).contains(text) {
        assert!(Instant::now() < end, "{text} never came");
        thread::sleep(Duration::from_millis(10));
    }
}

fn refused(words: &[&str]) -> Error {
    dartel_mux::parse(words).unwrap_err()
}

fn argument(words: &[&str]) -> String {
    match refused(words) {
        Error::Argument(reason) => reason,
        error => panic!("{words:?} gave {error:?}"),
    }
}

fn opened(name: &str, directory: Option<&str>, input: &[u8]) -> Request {
    Request::Open {
        name: name.to_owned(),
        directory: directory.map(PathBuf::from),
        input: input.to_vec(),
    }
}

fn sent(bytes: &[u8]) -> Request {
    Request::Send {
        name: "work".to_owned(),
        bytes: bytes.to_vec(),
    }
}

#[test]
fn parse_reads_every_request() {
    let requests: [(&[&str], Request); 8] = [
        (&[], Request::New(String::new())),
        (&["new"], Request::New(String::new())),
        (&["new", "work"], Request::New("work".to_owned())),
        (&["attach"], Request::Attach(String::new())),
        (&["attach", "work"], Request::Attach("work".to_owned())),
        (&["list"], Request::List),
        (&["kill", "work"], Request::Kill("work".to_owned())),
        (&["server"], Request::Server),
    ];
    for (words, request) in requests {
        assert_eq!(dartel_mux::parse(words).unwrap(), request, "{words:?}");
    }
}

#[test]
fn parse_refuses_wrong_arguments() {
    let wrong: [&[&str]; 4] = [&["kill"], &["list", "work"], &["new", "a", "b"], &["start"]];
    for words in wrong {
        assert!(matches!(refused(words), Error::Usage), "{words:?}");
    }
}

#[test]
fn parse_refuses_a_long_name_or_a_control_character() {
    let long = "a".repeat(NAME + 1);
    assert!(matches!(refused(&["new", &long]), Error::Name));
    assert!(matches!(refused(&["kill", "a\u{7}"]), Error::Name));
    assert_eq!(
        dartel_mux::parse(&["attach", &"a".repeat(NAME)]).unwrap(),
        Request::Attach("a".repeat(NAME))
    );
}

#[test]
fn parse_reads_the_options_of_open_before_its_command() {
    let requests: [(&[&str], Request); 5] = [
        (&["open"], opened("", None, b"")),
        (
            &["open", "--name", "work", "--cwd", "src"],
            opened("work", Some("src"), b""),
        ),
        (
            &["open", "make", "--name", "x"],
            opened("", None, b"make --name x\r"),
        ),
        (
            &["open", "--name", "work", "--", "--help"],
            opened("work", None, b"--help\r"),
        ),
        (
            &["open", "--name", "a", "--name", "b"],
            opened("b", None, b""),
        ),
    ];
    for (words, request) in requests {
        assert_eq!(dartel_mux::parse(words).unwrap(), request, "{words:?}");
    }
}

#[test]
fn parse_reads_what_read_prints() {
    let requests: [(&[&str], Take); 4] = [
        (&["read", "work"], Take::Screen),
        (&["read", "work", "--lines", "40"], Take::Lines(40)),
        (&["read", "--lines", "40", "work"], Take::Lines(40)),
        (&["read", "work", "--output"], Take::Output),
    ];
    for (words, take) in requests {
        assert_eq!(
            dartel_mux::parse(words).unwrap(),
            Request::Read {
                name: "work".to_owned(),
                take
            },
            "{words:?}"
        );
    }
}

#[test]
fn parse_joins_the_text_of_send_with_single_spaces() {
    let requests: [(&[&str], Request); 5] = [
        (&["send", "work", "echo", "a  b", "c"], sent(b"echo a  b c")),
        (&["send", "work", "--enter", "ls"], sent(b"ls\r")),
        (&["send", "work", "--enter"], sent(b"\r")),
        (&["send", "work", "ls", "--enter"], sent(b"ls --enter")),
        (&["send", "work", "--", "--help"], sent(b"--help")),
    ];
    for (words, request) in requests {
        assert_eq!(dartel_mux::parse(words).unwrap(), request, "{words:?}");
    }
}

#[test]
fn parse_keeps_text_of_send_that_is_not_utf8() {
    let words = [
        OsStr::new("send"),
        OsStr::new("work"),
        OsStr::from_bytes(b"\xff"),
    ];
    assert_eq!(dartel_mux::parse(&words).unwrap(), sent(b"\xff"));
}

#[test]
fn parse_reads_the_timeout_of_wait_with_a_fraction() {
    let wait = |timeout| Request::Wait {
        name: "work".to_owned(),
        timeout,
    };
    assert_eq!(dartel_mux::parse(&["wait", "work"]).unwrap(), wait(None));
    assert_eq!(
        dartel_mux::parse(&["wait", "work", "--timeout", "0.5"]).unwrap(),
        wait(Some(Duration::from_millis(500)))
    );
}

#[test]
fn parse_says_which_argument_is_wrong() {
    let wrong: [(&[&str], &str); 11] = [
        (&["read"], "read takes one session name"),
        (&["wait", "a", "b"], "wait takes one session name"),
        (
            &["send", "work"],
            "send takes a session name and the text to type",
        ),
        (
            &["read", "work", "--output", "--lines", "2"],
            "read takes --lines or --output, not both",
        ),
        (
            &["read", "work", "--lines", "x"],
            "`x` is not a number of lines",
        ),
        (
            &["wait", "work", "--timeout", "-1"],
            "`-1` is not a number of seconds",
        ),
        (&["read", "work", "--lines"], "`--lines` needs a value"),
        (
            &["read", "work", "--enter"],
            "`--enter` is not an option of read",
        ),
        (
            &["read", "work", "--lines=4"],
            "`--lines=4` is not an option of read",
        ),
        (
            &["send", "work", "--enter=1", "ls"],
            "`--enter=1` is not an option of send",
        ),
        (
            &["open", "--size", "80"],
            "`--size` is not an option of open",
        ),
    ];
    for (words, reason) in wrong {
        assert_eq!(argument(words), reason);
    }
}

#[test]
fn parse_refuses_a_text_over_a_million_bytes() {
    let text = "a".repeat(1_000_000);
    assert_eq!(
        dartel_mux::parse(&["send", "work", &text]).unwrap(),
        sent(text.as_bytes())
    );
    assert_eq!(
        argument(&["send", "work", "--enter", &text]),
        "the text is longer than 1000000 bytes"
    );
}

#[test]
fn parse_refuses_a_control_character_in_the_name_of_a_session_to_open() {
    assert!(matches!(
        refused(&["open", "--name", "a\u{7}"]),
        Error::Name
    ));
    assert!(matches!(refused(&["read", "a\u{7}"]), Error::Name));
}

#[test]
fn help_belongs_to_the_command_that_takes_it_as_an_option() {
    for command in ["open", "read", "send", "wait"] {
        let text = help(&[command, "--help"]).unwrap();
        assert!(text.starts_with(&format!("Usage: dartel mux {command} ")));
    }
    assert_eq!(help(&["--help"]), Some(HELP));
    assert_eq!(help(&["attach", "work", "--help"]), Some(HELP));
}

#[test]
fn help_in_a_text_or_a_command_is_no_option() {
    assert_eq!(help(&["send", "work", "git", "--help"]), None);
    assert_eq!(help(&["open", "git", "--help"]), None);
    assert_eq!(help(&["list"]), None);
    assert_eq!(help(&[""; 0]), None);
}

#[test]
fn socket_is_named_mux_sock_in_the_directory() {
    assert_eq!(
        dartel_mux::socket(Path::new("/state/dartel")),
        Path::new("/state/dartel/mux.sock")
    );
}

#[test]
fn list_without_a_server_prints_nothing() {
    let directory = scratch();
    assert_eq!(
        run(&["list"], &directory, no_terminal).unwrap(),
        Vec::<u8>::new()
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn kill_without_a_server_names_the_missing_session() {
    let directory = scratch();
    let error = run(&["kill", "work"], &directory, no_terminal).unwrap_err();
    assert_eq!(error.to_string(), "no session is named work");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn kill_through_a_server_names_the_missing_session() {
    let directory = scratch();
    let _serving = serve(&directory);
    let error = run(&["kill", "work"], &directory, no_terminal).unwrap_err();
    assert!(matches!(error, Error::Refused(_)));
    assert_eq!(error.to_string(), "no session is named work");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_shell_inside_a_session_shows_no_session() {
    let directory = scratch();
    let nested = Place {
        nested: true,
        ..place(&directory)
    };
    let error = dartel_mux::run(&["new"], &nested, no_server, no_terminal, Vec::new()).unwrap_err();
    assert!(matches!(error, Error::Nested));
    assert!(error.to_string().contains("DARTEL_MUX"));
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_session_needs_a_terminal() {
    let directory = scratch();
    let error = run(&["attach"], &directory, no_terminal).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the terminal cannot be opened: no terminal"
    );
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn attach_without_a_server_is_refused() {
    let directory = scratch();
    let (_master, slave) = pair();
    let error = run(&["attach"], &directory, move || Tty::new(slave)).unwrap_err();
    assert_eq!(error.to_string(), "no session runs");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_session_shows_in_a_pseudo_terminal_until_its_shell_exits() {
    let directory = scratch();
    let serving = serve(&directory);
    let (master, slave) = pair();
    let mut reader = master.try_clone().unwrap();
    let (sender, shown) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            if sender.send(buffer[..count].to_vec()).is_err() {
                return;
            }
        }
    });
    let typing = thread::spawn(move || {
        let end = Instant::now() + WAIT;
        let mut seen = Vec::new();
        while !seen.contains(&b'$') {
            let left = end.saturating_duration_since(Instant::now());
            seen.extend(shown.recv_timeout(left).unwrap());
        }
        (&master).write_all(b"exit\r").unwrap();
    });
    let output = run(&["new", "work"], &directory, move || Tty::new(slave)).unwrap();
    assert_eq!(output, b"[session work exited]\n");
    typing.join().unwrap();
    serving.join().unwrap().unwrap();
    assert!(!dartel_mux::socket(&directory).exists());
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn open_prints_the_name_of_the_session() {
    let directory = scratch();
    let _serving = serve(&directory);
    assert_eq!(told(&["open", "--name", "work"], &directory), "work\n");
    assert_eq!(told(&["open"], &directory), "0\n");
    assert_eq!(told(&["list"], &directory), "work: 1 window\n0: 1 window\n");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn open_works_in_a_shell_of_a_session() {
    let directory = scratch();
    let _serving = serve(&directory);
    let nested = Place {
        nested: true,
        ..place(&directory)
    };
    let mut output = Vec::new();
    dartel_mux::run(&["open"], &nested, no_server, no_terminal, &mut output).unwrap();
    assert_eq!(output, b"0\n");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn open_starts_the_shell_in_a_directory_under_the_current_one() {
    let directory = scratch();
    let _serving = serve(&directory);
    fs::create_dir(directory.join("inner")).unwrap();
    let words = [
        "open",
        "--name",
        "work",
        "--cwd",
        "inner",
        "echo",
        "${PWD##*/}$((1+1))",
    ];
    told(&words, &directory);
    reads(&directory, "inner2");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn open_refuses_a_directory_that_does_not_exist() {
    let directory = scratch();
    let error = run(&["open", "--cwd", "missing"], &directory, no_terminal).unwrap_err();
    assert_eq!(error.to_string(), "`missing` is not a directory");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn read_prints_what_a_command_that_send_typed_wrote() {
    let directory = scratch();
    let _serving = serve(&directory);
    told(&["open", "--name", "work"], &directory);
    reads(&directory, "$");
    let typed = ["send", "work", "--enter", "echo", "mux$((1+1))"];
    assert_eq!(told(&typed, &directory), "");
    reads(&directory, "mux2");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn wait_ends_with_an_outcome_of_its_own_at_the_timeout() {
    let directory = scratch();
    let _serving = serve(&directory);
    told(&["open", "--name", "work"], &directory);
    reads(&directory, "$");
    told(&["send", "work", "--enter", "sleep 30"], &directory);
    let mut output = Vec::new();
    let outcome = dartel_mux::run(
        &["wait", "work", "--timeout", "0.2"],
        &place(&directory),
        no_server,
        no_terminal,
        &mut output,
    );
    assert_eq!(outcome.unwrap(), Outcome::Expired);
    assert_eq!(output, b"");
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn a_session_is_missing_without_a_server() {
    let directory = scratch();
    let commands: [&[&str]; 3] = [
        &["read", "work"],
        &["send", "work", "ls"],
        &["wait", "work"],
    ];
    for words in commands {
        let error = run(words, &directory, no_terminal).unwrap_err();
        assert_eq!(error.to_string(), "no session is named work");
    }
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn errors_say_what_failed() {
    assert_eq!(
        Error::Timeout(WAIT).to_string(),
        "the server did not listen within 10 seconds"
    );
    assert_eq!(
        Error::Failed(String::new()).to_string(),
        "the server ended before it listened"
    );
    assert_eq!(
        Error::Name.to_string(),
        format!("a session name has at most {NAME} bytes and no control characters")
    );
}

#[test]
fn absolute_state_home_holds_the_directory() {
    assert_eq!(
        directory(
            Some(OsString::from("/home/u")),
            Some(OsString::from("/state"))
        ),
        Some(PathBuf::from("/state/dartel"))
    );
}

#[test]
fn relative_state_home_falls_back_to_the_home_directory() {
    assert_eq!(
        directory(
            Some(OsString::from("/home/u")),
            Some(OsString::from("state"))
        ),
        Some(PathBuf::from("/home/u/.local/state/dartel"))
    );
}

#[test]
fn directory_is_unknown_without_a_home_directory() {
    assert_eq!(directory(Some(OsString::new()), None), None);
    assert_eq!(directory(None, None), None);
}

#[test]
fn alone_names_the_command_in_the_help_of_every_command() {
    for command in ["open", "read", "send", "wait"] {
        let text = alone(help(&[command, "--help"]).unwrap());
        assert!(text.starts_with(&format!("Usage: dartel-mux {command} ")));
        assert!(!text.contains("dartel mux"));
    }
}

#[test]
fn alone_names_the_command_and_the_fixed_history() {
    let help = alone(HELP);
    assert!(help.starts_with("Usage: dartel-mux [new [NAME]]\n"));
    assert!(!help.contains("dartel mux"));
    assert!(!help.contains("scrollback setting"));
    assert!(help.contains(&format!("A pane keeps {SCROLLBACK} lines of history.")));
}
