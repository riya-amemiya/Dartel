#![cfg(unix)]

mod client;
mod control;
mod help;
pub mod keys;
pub mod layout;
pub mod mouse;
mod pane;
pub mod screen;
pub mod server;
pub mod wire;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use dartel_pty::{Size, Starter};
use dartel_tty::Tty;

use server::{HELLO, Server, Settings};
use wire::{Ending, Message, Take};

pub const HELP: &str = help::MUX;
pub const VARIABLE: &str = "DARTEL_MUX";
pub const SOCKET: &str = "mux.sock";
pub const READY: &str = "ready";
pub const NAME: usize = 255;
pub const SCROLLBACK: usize = 10_000;

const LINE: u64 = 4096;
const COLS: u16 = 80;
const ROWS: u16 = 24;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    New(String),
    Attach(String),
    List,
    Kill(String),
    Open {
        name: String,
        directory: Option<PathBuf>,
        input: Vec<u8>,
    },
    Read {
        name: String,
        take: Take,
    },
    Send {
        name: String,
        bytes: Vec<u8>,
    },
    Wait {
        name: String,
        timeout: Option<Duration>,
    },
    Server,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Expired,
}

#[derive(Debug)]
pub enum Error {
    Usage,
    Argument(String),
    Name,
    Nested,
    Terminal(io::Error),
    Start(io::Error),
    Failed(String),
    Timeout(Duration),
    Socket(PathBuf, io::Error),
    NotSocket(PathBuf),
    Refused(String),
    Lost(io::Error),
    Serve(io::Error),
    Output(io::Error),
}

#[derive(Clone, Debug)]
pub struct Place {
    pub directory: PathBuf,
    pub scrollback: usize,
    pub executable: Option<PathBuf>,
    pub starter: Starter,
    pub here: PathBuf,
    pub nested: bool,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usage => formatter.write_str("the arguments are wrong"),
            Error::Name => write!(
                formatter,
                "a session name has at most {NAME} bytes and no control characters"
            ),
            Error::Nested => formatter.write_str(
                "this shell runs in a session of dartel mux, as DARTEL_MUX says, so no session \
                 shows here; unset DARTEL_MUX to show one inside it anyway",
            ),
            Error::Terminal(error) => write!(formatter, "the terminal cannot be opened: {error}"),
            Error::Start(error) => write!(formatter, "the server cannot start: {error}"),
            Error::Failed(reason) if reason.is_empty() => {
                formatter.write_str("the server ended before it listened")
            }
            Error::Argument(reason) | Error::Failed(reason) | Error::Refused(reason) => {
                formatter.write_str(reason)
            }
            Error::Timeout(deadline) => write!(
                formatter,
                "the server did not listen within {} seconds",
                deadline.as_secs_f64()
            ),
            Error::Socket(path, error) => write!(formatter, "{}: {error}", path.display()),
            Error::NotSocket(path) => write!(formatter, "{} is not a socket", path.display()),
            Error::Lost(error) => write!(formatter, "the connection to the server broke: {error}"),
            Error::Serve(error) => write!(formatter, "the server stopped: {error}"),
            Error::Output(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {}

fn named(name: &str) -> Result<String, Error> {
    if name.len() > NAME || name.chars().any(char::is_control) {
        Err(Error::Name)
    } else {
        Ok(name.to_owned())
    }
}

fn owned(words: &[impl AsRef<OsStr>]) -> Vec<OsString> {
    words
        .iter()
        .map(|word| word.as_ref().to_os_string())
        .collect()
}

#[must_use]
pub fn help(words: &[impl AsRef<OsStr>]) -> Option<&'static str> {
    control::help(&owned(words))
}

pub fn parse(words: &[impl AsRef<OsStr>]) -> Result<Request, Error> {
    let words = owned(words);
    if let Some(request) = control::parse(&words) {
        return request;
    }
    let words: Option<Vec<&str>> = words.iter().map(|word| word.to_str()).collect();
    match words.ok_or(Error::Usage)?.as_slice() {
        [] | ["new"] => Ok(Request::New(String::new())),
        ["new", name] => named(name).map(Request::New),
        ["attach"] => Ok(Request::Attach(String::new())),
        ["attach", name] => named(name).map(Request::Attach),
        ["list"] => Ok(Request::List),
        ["kill", name] => named(name).map(Request::Kill),
        ["server"] => Ok(Request::Server),
        _ => Err(Error::Usage),
    }
}

#[must_use]
pub fn directory(home: Option<OsString>, state_home: Option<OsString>) -> Option<PathBuf> {
    state_home
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            home.filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(".local/state"))
        })
        .map(|base| base.join("dartel"))
}

#[must_use]
pub fn alone(text: &str) -> String {
    text.replace("dartel mux", "dartel-mux").replace(
        "the number of lines of history that the\nscrollback setting names",
        &format!("{SCROLLBACK} lines of history"),
    )
}

#[must_use]
pub fn socket(directory: &Path) -> PathBuf {
    directory.join(SOCKET)
}

fn say(mut output: impl Write, text: impl AsRef<[u8]>) -> Result<(), Error> {
    output
        .write_all(text.as_ref())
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

fn ask(
    stream: &UnixStream,
    message: &Message,
    patience: Option<Duration>,
) -> Result<(Outcome, Vec<u8>), Error> {
    let mut answer = Vec::new();
    stream
        .set_read_timeout(patience)
        .and_then(|()| wire::write(stream, message))
        .map_err(Error::Lost)?;
    loop {
        match wire::read(stream).map_err(Error::Lost)? {
            Message::Output(bytes) => answer.extend(bytes),
            Message::End {
                ending: Ending::Refused,
                text,
            } => return Err(Error::Refused(text)),
            Message::End { text, .. } => {
                answer.extend(text.into_bytes());
                return Ok((Outcome::Done, answer));
            }
            Message::Expired => return Ok((Outcome::Expired, answer)),
            _ => {
                return Err(Error::Lost(io::Error::new(
                    ErrorKind::InvalidData,
                    "the server answered with no end",
                )));
            }
        }
    }
}

fn tell(
    place: &Place,
    name: &str,
    message: &Message,
    patience: Option<Duration>,
) -> Result<(Outcome, Vec<u8>), Error> {
    let stream = probe(&socket(&place.directory))?
        .ok_or_else(|| Error::Refused(format!("no session is named {name}")))?;
    ask(&stream, message, patience)
}

fn reason(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    line.strip_prefix("dartel: ").unwrap_or(line).to_owned()
}

fn launch(path: &Path, mut command: Command) -> Result<UnixStream, Error> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Error::Start)?;
    let stdout = child.stdout.take();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        if let Some(stdout) = stdout {
            let _ = BufReader::new(stdout.take(LINE)).read_line(&mut line);
        }
        let _ = sender.send(line);
    });
    match receiver.recv_timeout(HELLO) {
        Ok(line) if line.trim_end() == READY => {
            UnixStream::connect(path).map_err(|error| Error::Socket(path.to_path_buf(), error))
        }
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
            Err(Error::Timeout(HELLO))
        }
    }
}

fn serve(place: &Place, mut output: impl Write) -> Result<(), Error> {
    let _ = rustix::process::setsid();
    let path = socket(&place.directory);
    if probe(&path)?.is_some() {
        return say(output, format!("{READY}\n"));
    }
    let settings = Settings {
        scrollback: place.scrollback,
        shell: None,
        executable: place.executable.clone(),
        starter: place.starter.clone(),
    };
    let server = match Server::bind(&path, settings) {
        Err(error) if error.kind() == ErrorKind::AddrInUse && probe(&path)?.is_some() => {
            return say(output, format!("{READY}\n"));
        }
        bound => bound.map_err(|error| Error::Socket(path.clone(), error))?,
    };
    if let Err(error) = say(&mut output, format!("{READY}\n")) {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    drop(output);
    server.run().map_err(Error::Serve)
}

fn session(
    place: &Place,
    start: impl FnOnce() -> Command,
    open: impl FnOnce() -> io::Result<Tty>,
    output: impl Write,
    name: String,
    new: bool,
) -> Result<(), Error> {
    if place.nested {
        return Err(Error::Nested);
    }
    let tty = open().map_err(Error::Terminal)?;
    let size = Size::of(&tty).map_err(Error::Terminal)?;
    let (cols, rows) = if size.cols == 0 || size.lines == 0 {
        (COLS, ROWS)
    } else {
        (size.cols, size.lines)
    };
    let path = socket(&place.directory);
    let stream = match probe(&path)? {
        Some(stream) => stream,
        None if new => launch(&path, start())?,
        None => return Err(Error::Refused("no session runs".to_owned())),
    };
    let hello = if new {
        Message::New {
            cols,
            rows,
            name,
            directory: place.here.clone(),
        }
    } else {
        Message::Attach { cols, rows, name }
    };
    match client::attach(&stream, &tty, &hello).map_err(Error::Lost)? {
        (Ending::Refused, text) => Err(Error::Refused(text)),
        (_, text) => say(output, format!("[{text}]\n")),
    }
}

fn begin(
    place: &Place,
    start: impl FnOnce() -> Command,
    output: impl Write,
    name: String,
    directory: Option<PathBuf>,
    input: Vec<u8>,
) -> Result<(), Error> {
    let start_directory = match directory {
        Some(directory) => Some(place.here.join(&directory))
            .filter(|path| path.is_dir())
            .ok_or_else(|| {
                Error::Argument(format!("`{}` is not a directory", directory.display()))
            })?,
        None => place.here.clone(),
    };
    let path = socket(&place.directory);
    let stream = match probe(&path)? {
        Some(stream) => stream,
        None => launch(&path, start())?,
    };
    let message = Message::Open {
        cols: COLS,
        rows: ROWS,
        name,
        directory: start_directory,
        input,
    };
    let (_, mut name) = ask(&stream, &message, Some(HELLO))?;
    name.push(b'\n');
    say(output, name)
}

pub fn run(
    words: &[impl AsRef<OsStr>],
    place: &Place,
    start: impl FnOnce() -> Command,
    open: impl FnOnce() -> io::Result<Tty>,
    output: impl Write,
) -> Result<Outcome, Error> {
    match parse(words)? {
        Request::New(name) => session(place, start, open, output, name, true)?,
        Request::Attach(name) => session(place, start, open, output, name, false)?,
        Request::List => {
            if let Some(stream) = probe(&socket(&place.directory))? {
                say(output, ask(&stream, &Message::List, Some(HELLO))?.1)?;
            }
        }
        Request::Kill(name) => {
            tell(place, &name.clone(), &Message::Kill { name }, Some(HELLO))?;
        }
        Request::Open {
            name,
            directory,
            input,
        } => begin(place, start, output, name, directory, input)?,
        Request::Read { name, take } => {
            let message = Message::Read {
                name: name.clone(),
                take,
            };
            say(output, tell(place, &name, &message, Some(HELLO))?.1)?;
        }
        Request::Send { name, bytes } => {
            let message = Message::Send {
                name: name.clone(),
                bytes,
            };
            tell(place, &name, &message, Some(HELLO))?;
        }
        Request::Wait { name, timeout } => {
            let message = Message::Wait {
                name: name.clone(),
                timeout: timeout
                    .map(|timeout| u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX)),
            };
            let (outcome, code) = tell(place, &name, &message, None)?;
            say(output, code)?;
            return Ok(outcome);
        }
        Request::Server => serve(place, output)?,
    }
    Ok(Outcome::Done)
}
