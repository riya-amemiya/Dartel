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
use dartel_mux::{Error, HELP, NAME, Place, Request, SCROLLBACK, alone, directory};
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

fn place(directory: &Path) -> Place {
    Place {
        directory: directory.to_path_buf(),
        scrollback: 100,
        executable: None,
        here: directory.to_path_buf(),
        nested: false,
    }
}

fn serve(directory: &Path) -> JoinHandle<io::Result<()>> {
    let settings = Settings {
        scrollback: 100,
        shell: Some("/bin/sh".into()),
        executable: None,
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

fn refused(words: &[&str]) -> Error {
    dartel_mux::parse(words).unwrap_err()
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
fn alone_names_the_command_and_the_fixed_history() {
    let help = alone(HELP);
    assert!(help.starts_with("Usage: dartel-mux [new [NAME]]\n"));
    assert!(!help.contains("dartel mux"));
    assert!(!help.contains("scrollback setting"));
    assert!(help.contains(&format!("A pane keeps {SCROLLBACK} lines of history.")));
}
