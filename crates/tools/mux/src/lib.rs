#![cfg(unix)]

mod client;
pub mod keys;
pub mod layout;
pub mod mouse;
mod pane;
pub mod screen;
pub mod server;
pub mod wire;

use std::ffi::OsString;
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

use dartel_pty::Size;
use dartel_tty::Tty;

use server::{HELLO, Server, Settings};
use wire::{Ending, Message};

pub const HELP: &str = r#"Usage: dartel mux [new [NAME]]
       dartel mux attach [NAME]
       dartel mux list
       dartel mux kill NAME

Run shells in sessions that live on after the terminal that shows them
closes, with windows and panes side by side, and show a session in any
terminal, such as one over ssh. No running Dartel is needed.

dartel mux and dartel mux new start a session named NAME, or named by the
lowest free number when NAME is left out, and show it in this terminal. The
first session starts a server in the background, which holds every session of
this user and ends with the last one. attach shows the session named NAME, or
the most recently used session that no terminal shows. A session shows in one
terminal at a time, so attaching it in another terminal detaches the first.
list prints every session with its number of windows, and kill ends the
session named NAME and hangs up every shell in it.

The last line of the screen lists the windows of the session, with a star on
the one shown. Every key goes to the shell in the active pane, except Ctrl+B,
which runs a command with the next key:

  d       Detach this terminal and leave the session running
  c       Open a window
  n, p    Show the next or the previous window
  0 to 9  Show the window of that number
  %       Split the pane side by side
  "       Split the pane top and bottom
  o       Move to the next pane
  Arrows  Move to the pane in that direction, or with Ctrl or Alt move the
          border of the pane by 1 or by 5 columns or lines, and again
          without Ctrl+B within half a second
  x       Hang up the shell in the pane, which closes the pane
  [       Scroll the history of the pane: k and j or the arrows move by line,
          b and f or Page Up and Page Down by page, g to the top, G to the
          bottom, and q or Escape leave
  Ctrl+B  Send Ctrl+B to the shell

A click moves to the pane under it, a drag with the left button moves a
border, and the wheel scrolls the history of the pane under it until the next
key goes to the shell. A program that turned on mouse reporting gets the mouse
over its pane. Most terminals select text while Shift is held. An OSC 8 link
in a pane opens with the click that opens links in this terminal.

A pane closes when its shell exits, a window with its last pane, and a session
with its last window. A pane keeps the number of lines of history that the
scrollback setting names.

A shell in a session has DARTEL_MUX set to the socket of the server, and
dartel mux shows no session inside such a shell. The socket is mux.sock, next
to the kept settings in $XDG_STATE_HOME/dartel, or ~/.local/state/dartel when
the variable is unset.

Options:
  --help  Print this help

Exit status:
  0  The session was detached or ended, the list was printed, or the session
     was killed
  1  The terminal cannot be opened, the server cannot start, no session has
     the name, or a session already has it, with one line on standard error
  2  The arguments are wrong, with the usage on standard error
"#;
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
    Server,
}

#[derive(Debug)]
pub enum Error {
    Usage,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub directory: PathBuf,
    pub scrollback: usize,
    pub executable: Option<PathBuf>,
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
            Error::Failed(reason) | Error::Refused(reason) => formatter.write_str(reason),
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

pub fn parse(words: &[&str]) -> Result<Request, Error> {
    match words {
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

fn say(mut output: impl Write, text: &str) -> Result<(), Error> {
    output
        .write_all(text.as_bytes())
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

fn ask(stream: &UnixStream, message: &Message) -> io::Result<(Ending, String)> {
    stream.set_read_timeout(Some(HELLO))?;
    wire::write(stream, message)?;
    match wire::read(stream)? {
        Message::End { ending, text } => Ok((ending, text)),
        _ => Err(io::Error::new(
            ErrorKind::InvalidData,
            "the server answered with no end",
        )),
    }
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
        return say(output, &format!("{READY}\n"));
    }
    let settings = Settings {
        scrollback: place.scrollback,
        shell: None,
        executable: place.executable.clone(),
    };
    let server =
        Server::bind(&path, settings).map_err(|error| Error::Socket(path.clone(), error))?;
    if let Err(error) = say(&mut output, &format!("{READY}\n")) {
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
        (_, text) => say(output, &format!("[{text}]\n")),
    }
}

pub fn run(
    words: &[&str],
    place: &Place,
    start: impl FnOnce() -> Command,
    open: impl FnOnce() -> io::Result<Tty>,
    output: impl Write,
) -> Result<(), Error> {
    match parse(words)? {
        Request::New(name) => session(place, start, open, output, name, true),
        Request::Attach(name) => session(place, start, open, output, name, false),
        Request::List => {
            let text = match probe(&socket(&place.directory))? {
                Some(stream) => ask(&stream, &Message::List).map_err(Error::Lost)?.1,
                None => String::new(),
            };
            say(output, &text)
        }
        Request::Kill(name) => {
            let answer = match probe(&socket(&place.directory))? {
                Some(stream) => ask(&stream, &Message::Kill { name }).map_err(Error::Lost)?,
                None => (Ending::Refused, format!("no session is named {name}")),
            };
            match answer {
                (Ending::Refused, text) => Err(Error::Refused(text)),
                _ => Ok(()),
            }
        }
        Request::Server => serve(place, output),
    }
}
