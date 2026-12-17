#![cfg(unix)]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use dartel_remote::identity;
use dartel_remote::keys::{self, AUTHORIZED, IDENTITY, Identity, PublicKey, Reason};
use dartel_remote::serve::{
    Action, COMMAND, Error, IDLE, Refusal, Request, SOCKET, STOPPED, Start, action, allow, allowed,
    already, foreground, listening, prepare, running, settings, socket, start, start_within, stop,
};
use dartel_remote::server::{HANDSHAKES, Settings};
use dartel_remote::transport::{self, ALIVE, SILENCE};
use hc_internal::args::{self, Matches, Stop};

const WAIT: Duration = Duration::from_secs(10);
const KEY: &str = "CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=";
const DAMAGED: &str = "not base64!\nCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk=\n";

static SCRATCH: AtomicUsize = AtomicUsize::new(0);

struct Lines {
    sender: Sender<String>,
    buffer: Vec<u8>,
}

struct Refusing;

struct Hosted {
    directory: PathBuf,
    address: SocketAddr,
    thread: Option<JoinHandle<Result<(), Error>>>,
}

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.buffer.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = self
            .sender
            .send(String::from_utf8_lossy(&self.buffer).into_owned());
        self.buffer.clear();
        Ok(())
    }
}

impl Write for Refusing {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn scratch() -> PathBuf {
    let directory = env::temp_dir().join(format!(
        "dartel-serve-{}-{}",
        process::id(),
        SCRATCH.fetch_add(1, Ordering::Relaxed)
    ));
    if directory.exists() {
        fs::remove_dir_all(&directory).unwrap();
    }
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

fn shell(directory: &Path) -> Settings {
    let mut settings = settings(directory, 1000);
    settings.shell = Some("/bin/sh".into());
    settings
}

fn lines() -> (Lines, Receiver<String>) {
    let (sender, receiver) = mpsc::channel();
    (
        Lines {
            sender,
            buffer: Vec::new(),
        },
        receiver,
    )
}

fn printed(run: impl FnOnce(&mut Vec<u8>) -> Result<(), Error>) -> String {
    let mut output = Vec::new();
    run(&mut output).unwrap();
    String::from_utf8(output).unwrap()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn host_in(directory: PathBuf) -> Hosted {
    let (output, receiver) = lines();
    let thread = thread::spawn({
        let directory = directory.clone();
        move || foreground(&directory, loopback(), shell(&directory), output)
    });
    let line = receiver.recv_timeout(WAIT).unwrap();
    let address = line
        .trim_end()
        .strip_prefix("the host listens on ")
        .unwrap()
        .parse()
        .unwrap();
    Hosted {
        directory,
        address,
        thread: Some(thread),
    }
}

fn hosted() -> Hosted {
    host_in(scratch())
}

impl Hosted {
    fn join(&mut self) -> Result<(), Error> {
        self.thread.take().unwrap().join().unwrap()
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = stop(&self.directory, io::sink());
            let _ = thread.join();
        }
        let _ = fs::remove_dir_all(&self.directory);
    }
}

fn script(text: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", text]);
    command
}

fn stale(directory: &Path) -> PathBuf {
    let path = socket(directory);
    drop(UnixListener::bind(&path).unwrap());
    path
}

fn ordinary(directory: &Path) -> PathBuf {
    let path = socket(directory);
    fs::write(&path, "not a socket").unwrap();
    path
}

fn matches(words: &[&str]) -> Result<Matches, Stop> {
    args::parse(
        &COMMAND,
        "dartel serve",
        words.iter().map(OsString::from).collect(),
    )
}

fn parse(words: &[&str]) -> Result<Action, Refusal> {
    let Ok(matches) = matches(words) else {
        panic!("{words:?} was refused");
    };
    action(matches)
}

fn refused(words: &[&str]) -> bool {
    matches!(matches(words), Err(Stop::Error(_)))
}

#[test]
fn parse_takes_no_words_as_a_start_in_the_background() {
    assert_eq!(parse(&[]), Ok(Action::Start));
}

#[test]
fn parse_takes_foreground_as_a_host_in_this_process() {
    assert_eq!(parse(&["--foreground"]), Ok(Action::Foreground));
}

#[test]
fn parse_takes_stop() {
    assert_eq!(parse(&["stop"]), Ok(Action::Stop));
}

#[test]
fn parse_takes_install() {
    assert_eq!(parse(&["install"]), Ok(Action::Install));
}

#[test]
fn parse_takes_allow_with_a_key_and_no_name() {
    assert_eq!(
        parse(&["allow", KEY]),
        Ok(Action::Allow {
            key: PublicKey([9; 32]),
            name: String::new()
        })
    );
}

#[test]
fn parse_takes_allow_with_a_key_and_a_name() {
    assert_eq!(
        parse(&["allow", KEY, "laptop"]),
        Ok(Action::Allow {
            key: PublicKey([9; 32]),
            name: "laptop".to_owned()
        })
    );
}

#[test]
fn parse_refuses_a_key_that_is_not_base64() {
    assert_eq!(
        parse(&["allow", "not base64!"]),
        Err(Refusal::Key(Reason::Base64))
    );
}

#[test]
fn parse_refuses_a_key_of_another_length() {
    assert_eq!(
        parse(&["allow", "CQkJ", "laptop"]),
        Err(Refusal::Key(Reason::Length(3)))
    );
}

#[test]
fn parse_refuses_allow_without_a_key() {
    assert!(refused(&["allow"]));
}

#[test]
fn parse_refuses_allow_with_words_after_the_name() {
    assert!(refused(&["allow", KEY, "laptop", "extra"]));
}

#[test]
fn parse_refuses_unknown_words_and_words_after_a_form() {
    for words in [
        ["restart"].as_slice(),
        &["--background"],
        &["stop", "now"],
        &["install", "--force"],
    ] {
        assert!(refused(words), "{words:?}");
    }
}

#[test]
fn parse_refuses_a_subcommand_after_foreground() {
    let Err(Refusal::Usage(text)) = parse(&["--foreground", "stop"]) else {
        panic!("--foreground stop was taken");
    };
    assert!(text.contains("the subcommand 'stop' cannot be used with '--foreground'"));
}

#[test]
fn request_words_parse_back_into_their_requests() {
    for request in [Request::Status, Request::Stop] {
        assert_eq!(
            Request::parse(&format!("{}\n", request.word())),
            Some(request)
        );
    }
}

#[test]
fn request_parse_refuses_other_lines() {
    for line in ["", "\n", "STOP\n", "stop now\n", "restart\n"] {
        assert_eq!(Request::parse(line), None);
    }
}

#[test]
fn settings_read_the_authorized_keys_of_the_directory_with_the_default_limits() {
    let directory = Path::new("/state/dartel");
    let settings = settings(directory, 2500);
    assert_eq!(settings.authorized, directory.join(AUTHORIZED));
    assert_eq!(settings.scrollback, 2500);
    assert_eq!(settings.shell, None);
    assert_eq!(settings.handshakes, HANDSHAKES);
    assert_eq!(settings.alive, ALIVE);
    assert_eq!(settings.silence, SILENCE);
}

#[test]
fn socket_is_serve_sock_in_the_directory() {
    assert_eq!(
        socket(Path::new("/state/dartel")),
        Path::new("/state/dartel").join(SOCKET)
    );
    assert_eq!(SOCKET, "serve.sock");
}

#[test]
fn listening_names_the_address_and_the_port() {
    assert_eq!(
        listening("0.0.0.0:7422"),
        "the host listens on 0.0.0.0:7422"
    );
}

#[test]
fn already_names_the_address_of_the_running_host() {
    assert_eq!(
        already("0.0.0.0:7422"),
        "a host already listens on 0.0.0.0:7422"
    );
}

#[test]
fn allowed_names_the_guest() {
    assert_eq!(allowed("laptop"), "laptop may connect from now on");
}

#[test]
fn allowed_without_a_name_names_the_key() {
    assert_eq!(allowed(""), "the key may connect from now on");
    assert_eq!(allowed("  "), "the key may connect from now on");
}

#[test]
fn allowed_turns_control_characters_into_spaces() {
    assert_eq!(
        allowed("lap\u{1b}[2Jtop\n"),
        "lap [2Jtop may connect from now on"
    );
}

#[test]
fn foreground_prints_the_address_it_listens_on() {
    let host = hosted();
    assert_eq!(host.address.ip().to_string(), "127.0.0.1");
    assert_ne!(host.address.port(), 0);
    assert!(TcpStream::connect(host.address).is_ok());
}

#[test]
fn foreground_creates_the_identity_when_it_is_missing() {
    let host = hosted();
    assert!(keys::read_identity(&host.directory).unwrap().is_some());
}

#[test]
fn foreground_makes_the_socket_and_its_directory_reachable_only_by_the_owner() {
    let directory = scratch();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
    let host = host_in(directory);
    assert_eq!(mode(&host.directory), 0o700);
    assert_eq!(mode(&socket(&host.directory)), 0o600);
}

#[test]
fn foreground_creates_a_missing_directory_with_mode_0700() {
    let parent = scratch();
    let host = host_in(parent.join("state"));
    assert_eq!(mode(&host.directory), 0o700);
    drop(host);
    fs::remove_dir_all(&parent).unwrap();
}

#[test]
fn running_reports_the_address_of_a_running_host() {
    let host = hosted();
    assert_eq!(
        running(&host.directory).unwrap(),
        Some(host.address.to_string())
    );
}

#[test]
fn running_reports_nothing_without_a_socket() {
    let directory = scratch();
    assert_eq!(running(&directory).unwrap(), None);
}

#[test]
fn running_removes_a_stale_socket() {
    let directory = scratch();
    let path = stale(&directory);
    assert_eq!(running(&directory).unwrap(), None);
    assert!(!path.exists());
}

#[test]
fn running_refuses_a_path_that_is_not_a_socket_and_keeps_it() {
    let directory = scratch();
    let path = ordinary(&directory);
    assert!(matches!(running(&directory), Err(Error::NotSocket(refused)) if refused == path));
    assert_eq!(fs::read_to_string(&path).unwrap(), "not a socket");
}

#[test]
fn running_reports_a_socket_path_that_cannot_be_reached() {
    let directory = scratch().join("x".repeat(120));
    assert!(
        matches!(running(&directory), Err(Error::Socket(path, _)) if path == socket(&directory))
    );
}

#[test]
fn foreground_finds_a_running_host_and_starts_no_second() {
    let host = hosted();
    let (output, receiver) = lines();
    foreground(&host.directory, loopback(), shell(&host.directory), output).unwrap();
    assert_eq!(
        receiver.recv_timeout(WAIT).unwrap(),
        format!("a host already listens on {}\n", host.address)
    );
}

#[test]
fn prepare_reports_a_running_host_with_its_address() {
    let host = hosted();
    assert!(matches!(
        prepare(&host.directory, loopback(), shell(&host.directory)),
        Ok(Start::Running(address)) if address == host.address.to_string()
    ));
}

#[test]
fn prepare_binds_the_address_it_reports() {
    let directory = scratch();
    let Ok(Start::Ready(ready)) = prepare(&directory, loopback(), shell(&directory)) else {
        panic!("the host did not start");
    };
    assert!(TcpStream::connect(ready.address()).is_ok());
    drop(ready);
    fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn foreground_refuses_a_port_in_use_and_leaves_no_socket() {
    let directory = scratch();
    let taken = TcpListener::bind(loopback()).unwrap();
    let address = taken.local_addr().unwrap();
    let error = foreground(&directory, address, shell(&directory), io::sink()).unwrap_err();
    assert!(matches!(error, Error::Bind(refused, _) if refused == address));
    assert!(!socket(&directory).exists());
}

#[test]
fn foreground_refuses_a_damaged_identity() {
    let directory = scratch();
    fs::write(directory.join(IDENTITY), DAMAGED).unwrap();
    let error = foreground(&directory, loopback(), shell(&directory), io::sink()).unwrap_err();
    assert!(matches!(
        error,
        Error::Identity(identity::Error::Read(path, keys::Error::Line { line: 1, reason: Reason::Base64 }))
            if path == directory.join(IDENTITY)
    ));
}

#[test]
fn foreground_refuses_an_identity_that_cannot_be_written() {
    let directory = scratch();
    fs::create_dir(directory.join(format!("{IDENTITY}.{}.tmp", process::id()))).unwrap();
    let error = foreground(&directory, loopback(), shell(&directory), io::sink()).unwrap_err();
    assert!(matches!(
        error,
        Error::Identity(identity::Error::Write(path, _)) if path == directory.join(IDENTITY)
    ));
}

#[test]
fn foreground_removes_the_socket_when_its_line_cannot_be_written() {
    let directory = scratch();
    let error = foreground(&directory, loopback(), shell(&directory), Refusing).unwrap_err();
    assert!(matches!(error, Error::Output(_)));
    assert!(!socket(&directory).exists());
}

#[test]
fn foreground_reports_a_running_host_to_an_output_that_fails() {
    let host = hosted();
    let error = foreground(
        &host.directory,
        loopback(),
        shell(&host.directory),
        Refusing,
    )
    .unwrap_err();
    assert!(matches!(error, Error::Output(_)));
}

#[test]
fn host_ignores_an_unknown_request_and_keeps_answering() {
    let host = hosted();
    let mut stream = UnixStream::connect(socket(&host.directory)).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    stream.write_all(b"restart\n").unwrap();
    let mut answer = String::new();
    BufReader::new(&stream).read_line(&mut answer).unwrap();
    assert_eq!(answer, "");
    assert_eq!(
        running(&host.directory).unwrap(),
        Some(host.address.to_string())
    );
}

#[test]
fn stop_stops_a_running_host() {
    let mut host = hosted();
    assert_eq!(
        printed(|output| stop(&host.directory, output)),
        format!("{STOPPED}\n")
    );
    assert!(host.join().is_ok());
}

#[test]
fn stop_closes_the_port_and_removes_the_socket() {
    let mut host = hosted();
    stop(&host.directory, io::sink()).unwrap();
    host.join().unwrap();
    assert!(!socket(&host.directory).exists());
    assert_eq!(
        TcpStream::connect(host.address).unwrap_err().kind(),
        ErrorKind::ConnectionRefused
    );
}

#[test]
fn stop_without_a_host_says_that_none_runs() {
    let directory = scratch();
    assert_eq!(
        printed(|output| stop(&directory, output)),
        format!("{IDLE}\n")
    );
}

#[test]
fn second_stop_says_that_none_runs() {
    let mut host = hosted();
    stop(&host.directory, io::sink()).unwrap();
    host.join().unwrap();
    assert_eq!(
        printed(|output| stop(&host.directory, output)),
        format!("{IDLE}\n")
    );
}

#[test]
fn stop_removes_a_stale_socket_and_says_that_none_runs() {
    let directory = scratch();
    let path = stale(&directory);
    assert_eq!(
        printed(|output| stop(&directory, output)),
        format!("{IDLE}\n")
    );
    assert!(!path.exists());
}

#[test]
fn stop_refuses_a_path_that_is_not_a_socket_and_keeps_it() {
    let directory = scratch();
    let path = ordinary(&directory);
    assert!(
        matches!(stop(&directory, io::sink()), Err(Error::NotSocket(refused)) if refused == path)
    );
    assert!(path.exists());
}

#[test]
fn stop_reports_a_socket_that_does_not_answer_the_stop() {
    let directory = scratch();
    let path = socket(&directory);
    let listener = UnixListener::bind(&path).unwrap();
    let silent = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        line
    });
    assert!(
        matches!(stop(&directory, io::sink()), Err(Error::Unanswered(refused)) if refused == path)
    );
    assert_eq!(silent.join().unwrap(), "stop\n");
}

#[test]
fn stop_reports_an_output_that_fails() {
    let directory = scratch();
    assert!(matches!(stop(&directory, Refusing), Err(Error::Output(_))));
}

#[test]
fn allow_lets_a_guest_into_a_running_host_without_a_restart() {
    let host = hosted();
    let guest = Identity::generate().unwrap();
    let refused = transport::connect(TcpStream::connect(host.address).unwrap(), &guest);
    assert!(matches!(refused, Err(transport::Error::Refused)));
    allow(&host.directory, &guest.public, "laptop", io::sink()).unwrap();
    assert!(transport::connect(TcpStream::connect(host.address).unwrap(), &guest).is_ok());
}

#[test]
fn allow_adds_the_key_with_its_name() {
    let directory = scratch();
    assert_eq!(
        printed(|output| allow(&directory, &PublicKey([9; 32]), "laptop", output)),
        "laptop may connect from now on\n"
    );
    assert_eq!(
        fs::read_to_string(directory.join(AUTHORIZED)).unwrap(),
        format!("{KEY} laptop\n")
    );
}

#[test]
fn allow_adds_the_key_without_a_name() {
    let directory = scratch();
    assert_eq!(
        printed(|output| allow(&directory, &PublicKey([9; 32]), "", output)),
        "the key may connect from now on\n"
    );
    assert_eq!(
        fs::read_to_string(directory.join(AUTHORIZED)).unwrap(),
        format!("{KEY}\n")
    );
}

#[test]
fn allow_refuses_a_key_that_is_already_authorized() {
    let directory = scratch();
    allow(&directory, &PublicKey([9; 32]), "laptop", io::sink()).unwrap();
    assert!(matches!(
        allow(&directory, &PublicKey([9; 32]), "desk", io::sink()),
        Err(Error::Keys(path, keys::Error::Duplicate(PublicKey([9, ..]))))
            if path == directory.join(AUTHORIZED)
    ));
}

#[test]
fn allow_reports_an_output_that_fails() {
    let directory = scratch();
    assert!(matches!(
        allow(&directory, &PublicKey([9; 32]), "", Refusing),
        Err(Error::Output(_))
    ));
}

#[test]
fn start_prints_the_line_of_the_host() {
    let directory = scratch();
    assert_eq!(
        printed(|output| start(
            &directory,
            script("echo 'the host listens on 127.0.0.1:9'"),
            output
        )),
        "the host listens on 127.0.0.1:9\n"
    );
}

#[test]
fn start_runs_the_host_in_a_process_group_of_its_own() {
    let directory = scratch();
    let line = printed(|output| start(&directory, script("echo $$ $(ps -o pgid= -p $$)"), output));
    let numbers: Vec<i32> = line
        .split_whitespace()
        .map(|word| word.parse().unwrap())
        .collect();
    assert_eq!(numbers.len(), 2);
    assert_eq!(numbers[0], numbers[1]);
    assert_ne!(
        numbers[1],
        rustix::process::getpgrp().as_raw_nonzero().get()
    );
}

#[test]
fn start_gives_the_host_the_null_device_as_standard_input() {
    let directory = scratch();
    assert_eq!(
        printed(|output| start(
            &directory,
            script("if read line; then echo input; else echo none; fi"),
            output
        )),
        "none\n"
    );
}

#[test]
fn start_reports_the_reason_of_a_host_that_fails() {
    let directory = scratch();
    let error = start(
        &directory,
        script("echo 'dartel: 127.0.0.1:9 cannot be bound: in use' >&2; exit 1"),
        io::sink(),
    )
    .unwrap_err();
    assert!(
        matches!(&error, Error::Failed(reason) if reason == "127.0.0.1:9 cannot be bound: in use")
    );
}

#[test]
fn start_keeps_a_reason_without_the_prefix_as_it_is() {
    let directory = scratch();
    let error = start(
        &directory,
        script("echo 'no shell' >&2; exit 1"),
        io::sink(),
    )
    .unwrap_err();
    assert!(matches!(&error, Error::Failed(reason) if reason == "no shell"));
}

#[test]
fn start_reports_a_host_that_ends_without_a_reason() {
    let directory = scratch();
    let error = start(&directory, script("exit 1"), io::sink()).unwrap_err();
    assert!(matches!(&error, Error::Failed(reason) if reason.is_empty()));
}

#[test]
fn start_gives_up_on_a_silent_host_and_ends_it() {
    let directory = scratch();
    let pid = directory.join("pid");
    let error = start_within(
        &directory,
        script(&format!("echo $$ > {}; exec sleep 30", pid.display())),
        Duration::from_millis(500),
        io::sink(),
    )
    .unwrap_err();
    assert!(matches!(error, Error::Timeout(deadline) if deadline == Duration::from_millis(500)));
    let pid: i32 = fs::read_to_string(&pid).unwrap().trim().parse().unwrap();
    assert!(
        rustix::process::test_kill_process(rustix::process::Pid::from_raw(pid).unwrap()).is_err()
    );
}

#[test]
fn start_reports_a_command_that_cannot_start() {
    let directory = scratch();
    let error = start(
        &directory,
        Command::new(directory.join("missing")),
        io::sink(),
    )
    .unwrap_err();
    assert!(matches!(error, Error::Spawn(failure) if failure.kind() == ErrorKind::NotFound));
}

#[test]
fn start_finds_a_running_host_and_starts_no_second() {
    let host = hosted();
    let marker = host.directory.join("started");
    assert_eq!(
        printed(|output| start(
            &host.directory,
            script(&format!("touch {}", marker.display())),
            output
        )),
        format!("a host already listens on {}\n", host.address)
    );
    assert!(!marker.exists());
}

#[test]
fn start_refuses_a_path_that_is_not_a_socket() {
    let directory = scratch();
    let path = ordinary(&directory);
    assert!(matches!(
        start(&directory, script("echo started"), io::sink()),
        Err(Error::NotSocket(refused)) if refused == path
    ));
}

#[test]
fn start_reports_an_output_that_fails() {
    let directory = scratch();
    assert!(matches!(
        start(&directory, script("echo started"), Refusing),
        Err(Error::Output(_))
    ));
}

#[test]
fn errors_name_what_failed() {
    let path = PathBuf::from("/state/dartel/serve.sock");
    let address: SocketAddr = "0.0.0.0:7422".parse().unwrap();
    for (error, text) in [
        (
            Error::Bind(address, io::Error::other("in use")),
            "0.0.0.0:7422 cannot be bound: in use",
        ),
        (
            Error::Socket(path.clone(), io::Error::other("refused")),
            "/state/dartel/serve.sock: refused",
        ),
        (
            Error::NotSocket(path.clone()),
            "/state/dartel/serve.sock is not a socket",
        ),
        (
            Error::Unanswered(path),
            "/state/dartel/serve.sock did not answer the stop",
        ),
        (
            Error::Spawn(io::Error::other("no such file")),
            "the host cannot start: no such file",
        ),
        (
            Error::Failed(String::new()),
            "the host ended before it listened",
        ),
        (Error::Failed("no shell".to_owned()), "no shell"),
        (
            Error::Timeout(Duration::from_secs(10)),
            "the host did not listen within 10 seconds",
        ),
        (
            Error::Serve(io::Error::other("too many files")),
            "the host stopped: too many files",
        ),
        (
            Error::Keys(
                PathBuf::from("/state/dartel/authorized-keys.txt"),
                keys::Error::Duplicate(PublicKey([9; 32])),
            ),
            "/state/dartel/authorized-keys.txt: the key CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk= is already authorized",
        ),
        (Error::Output(io::Error::other("closed")), "closed"),
        (
            Error::Identity(identity::Error::Generate(transport::Error::Timeout)),
            "the identity could not be generated: the peer did not finish the handshake in time",
        ),
    ] {
        assert_eq!(error.to_string(), text);
    }
}
