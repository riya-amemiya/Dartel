use std::fmt;
use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use hc_internal::args::{self, Matches, REQUIRED, Spec, Stop, Value, flag, positional};

use crate::identity::{self, Load};
use crate::keys::{self, AUTHORIZED, IDENTITY, PublicKey, Reason};
use crate::server::{self, Server, Settings, Stopper};
use crate::transport;

pub const SOCKET: &str = "serve.sock";
pub const START: Duration = Duration::from_secs(10);
pub const STOPPED: &str = "the host stopped";
pub const IDLE: &str = "no host runs";

const LINE: u64 = 4096;
const RETRY: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    Foreground,
    Stop,
    Allow { key: PublicKey, name: String },
    Install,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Usage(String),
    Key(Reason),
}

static PLAIN: &[Spec] = &[flag("help", "help").act(args::Action::Help)];

static ALLOWED: &[Spec] = &[
    flag("help", "help").act(args::Action::Help),
    positional("KEY", 1).bits(REQUIRED),
    positional("NAME", 2),
];

static HOSTED: &[Spec] = &[
    flag("foreground", "foreground"),
    flag("help", "help").act(args::Action::Help),
];

static STOP: args::Command = args::Command::new(
    "stop",
    "Stop the running host and every shell it started",
    PLAIN,
);

static ALLOW: args::Command =
    args::Command::new("allow", "Let in the guest whose public key is KEY", ALLOWED);

static INSTALL: args::Command =
    args::Command::new("install", "Start the host at every login", PLAIN);

pub static COMMAND: args::Command = args::Command::new(
    "serve",
    "Host shells of this machine for the remote mode",
    HOSTED,
)
.subcommands(&[&STOP, &ALLOW, &INSTALL]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Status,
    Stop,
}

#[derive(Debug)]
pub enum Error {
    Identity(identity::Error),
    Bind(SocketAddr, io::Error),
    Socket(PathBuf, io::Error),
    NotSocket(PathBuf),
    Unanswered(PathBuf),
    Spawn(io::Error),
    Failed(String),
    Timeout(Duration),
    Serve(io::Error),
    Keys(PathBuf, keys::Error),
    Output(io::Error),
}

pub struct Host {
    server: Server,
    stopper: Stopper,
    control: UnixListener,
    path: PathBuf,
    address: SocketAddr,
}

pub enum Start {
    Ready(Host),
    Running(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Identity(error) => error.fmt(formatter),
            Error::Bind(address, error) => write!(formatter, "{address} cannot be bound: {error}"),
            Error::Socket(path, error) => write!(formatter, "{}: {error}", path.display()),
            Error::NotSocket(path) => write!(formatter, "{} is not a socket", path.display()),
            Error::Unanswered(path) => {
                write!(formatter, "{} did not answer the stop", path.display())
            }
            Error::Spawn(error) => write!(formatter, "the host cannot start: {error}"),
            Error::Failed(reason) if reason.is_empty() => {
                formatter.write_str("the host ended before it listened")
            }
            Error::Failed(reason) => formatter.write_str(reason),
            Error::Timeout(deadline) => write!(
                formatter,
                "the host did not listen within {} seconds",
                deadline.as_secs_f64()
            ),
            Error::Serve(error) => write!(formatter, "the host stopped: {error}"),
            Error::Keys(path, error) => write!(formatter, "{}: {error}", path.display()),
            Error::Output(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {}

impl Request {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Request::Status => "status",
            Request::Stop => "stop",
        }
    }

    #[must_use]
    pub fn parse(line: &str) -> Option<Request> {
        match line.trim_end() {
            "status" => Some(Request::Status),
            "stop" => Some(Request::Stop),
            _ => None,
        }
    }
}

fn text(matches: &mut Matches, id: &str) -> String {
    matches.one(id).and_then(Value::text).unwrap_or_default()
}

pub fn action(mut matches: Matches) -> Result<Action, Refusal> {
    let foreground = matches.has("foreground");
    match matches.subcommand() {
        None if foreground => Ok(Action::Foreground),
        None => Ok(Action::Start),
        Some((word, _)) if foreground => match matches.error(&format!(
            "the subcommand '{word}' cannot be used with '--foreground'"
        )) {
            Stop::Error(text) => Err(Refusal::Usage(text)),
            Stop::Help { .. } | Stop::Version => Err(Refusal::Usage(String::new())),
        },
        Some(("stop", _)) => Ok(Action::Stop),
        Some(("install", _)) => Ok(Action::Install),
        Some((_, mut allow)) => Ok(Action::Allow {
            key: text(&mut allow, "KEY").parse().map_err(Refusal::Key)?,
            name: text(&mut allow, "NAME"),
        }),
    }
}

#[must_use]
pub fn settings(directory: &Path, scrollback: usize) -> Settings {
    Settings {
        authorized: directory.join(AUTHORIZED),
        scrollback,
        shell: None,
        handshakes: server::HANDSHAKES,
        alive: transport::ALIVE,
        silence: transport::SILENCE,
    }
}

#[must_use]
pub fn socket(directory: &Path) -> PathBuf {
    directory.join(SOCKET)
}

#[must_use]
pub fn listening(address: &str) -> String {
    format!("the host listens on {address}")
}

#[must_use]
pub fn already(address: &str) -> String {
    format!("a host already listens on {address}")
}

#[must_use]
pub fn allowed(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    match name.trim() {
        "" => "the key may connect from now on".to_owned(),
        name => format!("{name} may connect from now on"),
    }
}

fn say(mut output: impl Write, line: &str) -> Result<(), Error> {
    writeln!(output, "{line}")
        .and_then(|()| output.flush())
        .map_err(Error::Output)
}

fn probe(path: &Path) -> Result<Option<UnixStream>, Error> {
    let failed = |error| Error::Socket(path.to_path_buf(), error);
    let error = match UnixStream::connect(path) {
        Ok(stream) => return Ok(Some(stream)),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => error,
    };
    if !fs::symlink_metadata(path)
        .map_err(failed)?
        .file_type()
        .is_socket()
    {
        return Err(Error::NotSocket(path.to_path_buf()));
    }
    if error.kind() != ErrorKind::ConnectionRefused {
        return Err(failed(error));
    }
    fs::remove_file(path).map_err(failed)?;
    Ok(None)
}

fn ask(mut stream: UnixStream, request: Request) -> io::Result<String> {
    stream.set_read_timeout(Some(START))?;
    writeln!(stream, "{}", request.word())?;
    let mut answer = String::new();
    BufReader::new(stream.take(LINE)).read_line(&mut answer)?;
    Ok(answer.trim_end().to_owned())
}

pub fn running(directory: &Path) -> Result<Option<String>, Error> {
    let path = socket(directory);
    probe(&path)?
        .map(|stream| ask(stream, Request::Status).map_err(|error| Error::Socket(path, error)))
        .transpose()
}

fn bind(directory: &Path, path: &Path) -> io::Result<UnixListener> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    fs::set_permissions(directory, Permissions::from_mode(0o700))?;
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub fn prepare(directory: &Path, address: SocketAddr, settings: Settings) -> Result<Start, Error> {
    if let Some(address) = running(directory)? {
        return Ok(Start::Running(address));
    }
    let identity = identity::load(directory).map_err(|error| {
        Error::Identity(match error {
            Load::Read(error) => identity::Error::Read(directory.join(IDENTITY), error),
            Load::Generate(error) => identity::Error::Generate(error),
            Load::Write(error) => identity::Error::Write(directory.join(IDENTITY), error),
        })
    })?;
    let listener = TcpListener::bind(address).map_err(|error| Error::Bind(address, error))?;
    let (bound, server, stopper) = listener
        .local_addr()
        .and_then(|bound| {
            let server = Server::new(listener, identity, settings);
            let stopper = server.stopper()?;
            Ok((bound, server, stopper))
        })
        .map_err(|error| Error::Bind(address, error))?;
    let path = socket(directory);
    let control = bind(directory, &path).map_err(|error| Error::Socket(path.clone(), error))?;
    Ok(Start::Ready(Host {
        server,
        stopper,
        control,
        path,
        address: bound,
    }))
}

fn answer(
    control: &UnixListener,
    stopper: &Stopper,
    address: &str,
    requester: &Sender<UnixStream>,
) {
    for stream in control.incoming() {
        let Ok(mut stream) = stream else {
            thread::sleep(RETRY);
            continue;
        };
        let mut line = String::new();
        let _ = stream
            .set_read_timeout(Some(START))
            .and_then(|()| BufReader::new((&stream).take(LINE)).read_line(&mut line));
        match Request::parse(&line) {
            Some(Request::Stop) => {
                let _ = requester.send(stream);
                stopper.stop();
                return;
            }
            Some(Request::Status) => {
                let _ = writeln!(stream, "{address}");
            }
            None => {}
        }
    }
}

impl Host {
    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn run(self) -> io::Result<()> {
        let Host {
            server,
            stopper,
            control,
            path,
            address,
        } = self;
        let (sender, receiver) = mpsc::channel();
        let address = address.to_string();
        let started = thread::Builder::new()
            .name("dartel-serve".into())
            .spawn(move || answer(&control, &stopper, &address, &sender));
        let result = started.and_then(|_| server.run());
        let _ = fs::remove_file(&path);
        if let Ok(mut stream) = receiver.try_recv() {
            let _ = writeln!(stream, "stopped");
        }
        result
    }
}

pub fn foreground(
    directory: &Path,
    address: SocketAddr,
    settings: Settings,
    mut output: impl Write,
) -> Result<(), Error> {
    match prepare(directory, address, settings)? {
        Start::Running(address) => say(output, &already(&address)),
        Start::Ready(host) => {
            if let Err(error) = say(&mut output, &listening(&host.address.to_string())) {
                let _ = fs::remove_file(&host.path);
                return Err(error);
            }
            drop(output);
            host.run().map_err(Error::Serve)
        }
    }
}

fn reason(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    line.strip_prefix("dartel: ").unwrap_or(line).to_owned()
}

pub fn start(directory: &Path, command: Command, output: impl Write) -> Result<(), Error> {
    start_within(directory, command, START, output)
}

pub fn start_within(
    directory: &Path,
    mut command: Command,
    deadline: Duration,
    output: impl Write,
) -> Result<(), Error> {
    if let Some(address) = running(directory)? {
        return say(output, &already(&address));
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(Error::Spawn)?;
    let stdout = child.stdout.take();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        if let Some(stdout) = stdout {
            let _ = BufReader::new(stdout.take(LINE)).read_line(&mut line);
        }
        let _ = sender.send(line);
    });
    match receiver.recv_timeout(deadline) {
        Ok(line) if !line.trim().is_empty() => say(output, line.trim()),
        Ok(_) => {
            let mut text = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = stderr.read_to_string(&mut text);
            }
            let _ = child.wait();
            Err(Error::Failed(reason(&text)))
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(Error::Timeout(deadline))
        }
    }
}

pub fn stop(directory: &Path, output: impl Write) -> Result<(), Error> {
    let path = socket(directory);
    let line = match probe(&path)? {
        Some(stream) => match ask(stream, Request::Stop) {
            Ok(answer) if answer == "stopped" => STOPPED,
            Ok(_) => return Err(Error::Unanswered(path)),
            Err(error) => return Err(Error::Socket(path, error)),
        },
        None => IDLE,
    };
    say(output, line)
}

pub fn allow(
    directory: &Path,
    key: &PublicKey,
    name: &str,
    output: impl Write,
) -> Result<(), Error> {
    keys::authorize(directory, key, name)
        .map_err(|error| Error::Keys(directory.join(AUTHORIZED), error))?;
    say(output, &allowed(name))
}
