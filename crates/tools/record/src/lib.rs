#![cfg(unix)]

mod cast;
mod json;
mod play;
mod reader;
mod relay;

use std::env;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dartel_pty::{Pty, Size, user_shell};
use dartel_tty::{Raw, Tty};
use hc_internal::args::{self, Action, HYPHEN, Matches, REQUIRED, Spec, flag, opt, positional};

pub use cast::{Cast, Header, decode, event_line, header_line, quote, seconds};
pub use play::{Pace, pause, play};
pub use reader::{Event, Kind, Recording, read};
pub use relay::{Inner, Outer, relay};

pub const TICK: Duration = Duration::from_millis(100);
const CAPTURED: [&str; 2] = ["SHELL", "TERM"];

pub const RECORD_HELP: &str = r"Usage: dartel record <FILE> [COMMAND]...

Run the shell named by SHELL, or COMMAND with its arguments, in a pseudo
terminal of its own with the size of this terminal, and save what it prints to
FILE. Without SHELL, /bin/zsh starts on macOS and /bin/sh on Linux. No running
Dartel is needed.

While the shell runs, this terminal is in raw mode. Every key goes to the
shell, Ctrl+C and Ctrl+Z included, and everything the shell prints goes to this
terminal and to FILE. The recording ends when the shell exits, and a resize of
this terminal reaches the shell and FILE. The keys are not recorded.

FILE is in the asciicast v2 format of asciinema, so asciinema plays it too, and
dartel replay plays it in a terminal. An existing FILE is never replaced.

Options:
  --help  Print this help, when it comes before COMMAND

Exit status:
  The exit status of the shell, or 128 plus the number of the signal that ended
  it. 1 when FILE exists, the command cannot start, or the terminal cannot be
  opened, with one line on standard error, and when the command line does not
  fit the usage, with the usage on standard error.
";

pub const REPLAY_HELP: &str = r"Usage: dartel replay [OPTIONS] <FILE>

Write the output of the recording FILE to standard output, and wait the
recorded pause before each event. Only the output is written, and the size of
the terminal stays as it is. A file that is not a recording, or a damaged line,
is refused before anything is played. Ctrl+C ends the command. No running
Dartel is needed.

Options:
  --speed N       Divide every pause by N, which is a number above zero.
                  --speed 4 plays four times as fast.
  --idle SECONDS  Cut every pause longer than SECONDS to SECONDS before the
                  speed divides it. --idle 0 writes the output without pauses.
  --help          Print this help

Exit status:
  0  The recording was played
  1  The file cannot be read or is not a recording, with one line on standard
     error, or the command line does not fit the usage, such as a wrong N or
     SECONDS, with the usage on standard error
";

#[derive(Debug)]
pub enum Error {
    Usage(String),
    Terminal(io::Error),
    Exists(PathBuf),
    Start(OsString, io::Error),
    Damaged { line: usize, reason: &'static str },
    File(PathBuf, Box<Error>),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usage(message) => formatter.write_str(message),
            Error::Terminal(error) => write!(formatter, "the terminal cannot be opened: {error}"),
            Error::Exists(file) => write!(formatter, "{}: the file exists", file.display()),
            Error::File(file, error) => write!(formatter, "{}: {error}", file.display()),
            Error::Start(program, error) => {
                write!(formatter, "{}: {error}", Path::new(program).display())
            }
            Error::Damaged { line, reason } => write!(formatter, "line {line}: {reason}"),
            Error::Io(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    pub file: PathBuf,
    pub pace: Pace,
}

#[must_use]
pub fn exit_code(status: ExitStatus) -> u8 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal))
        .map_or(1, |code| code as u8)
}

#[must_use]
pub fn captured(values: [Option<OsString>; 2]) -> Vec<(String, String)> {
    CAPTURED
        .into_iter()
        .zip(values)
        .filter_map(|(name, value)| Some((name.to_owned(), value?.to_string_lossy().into_owned())))
        .collect()
}

#[must_use]
pub fn command(words: &[OsString], shell: Option<OsString>) -> Command {
    match words.split_first() {
        Some((program, arguments)) => {
            let mut command = Command::new(program);
            command.args(arguments);
            command
        }
        None => Command::new(user_shell(shell)),
    }
}

fn speed(text: &str) -> Result<(), String> {
    match text.parse::<f64>() {
        Ok(speed) if speed.is_finite() && speed > 0.0 => Ok(()),
        _ => Err("not a number above zero".to_owned()),
    }
}

fn idle(text: &str) -> Result<(), String> {
    match text.parse::<f64>() {
        Ok(idle) if idle.is_finite() && idle >= 0.0 => Ok(()),
        _ => Err("not a number of seconds from zero up".to_owned()),
    }
}

static RECORD_SPECS: &[Spec] = &[
    flag("help", "help").act(Action::Help),
    positional("FILE", 1).bits(REQUIRED).kind(args::Kind::Path),
    positional("COMMAND", 2)
        .append()
        .bits(HYPHEN)
        .kind(args::Kind::Path),
];

pub static RECORD: args::Command =
    args::Command::new("record", "Save what a shell prints to a file", RECORD_SPECS);

static REPLAY_SPECS: &[Spec] = &[
    opt("speed", "speed", "N")
        .bits(HYPHEN)
        .kind(args::Kind::Checked(speed)),
    opt("idle", "idle", "SECONDS")
        .bits(HYPHEN)
        .kind(args::Kind::Checked(idle)),
    flag("help", "help").act(Action::Help),
    positional("FILE", 1).bits(REQUIRED).kind(args::Kind::Path),
];

pub static REPLAY: args::Command =
    args::Command::new("replay", "Play a recording in the terminal", REPLAY_SPECS);

#[must_use]
pub fn record_arguments(mut matches: Matches) -> Vec<OsString> {
    matches
        .paths("FILE")
        .into_iter()
        .chain(matches.paths("COMMAND"))
        .map(PathBuf::into_os_string)
        .collect()
}

#[must_use]
pub fn replaying(mut matches: Matches) -> Replay {
    Replay {
        file: matches.paths("FILE").into_iter().next().unwrap_or_default(),
        pace: Pace {
            speed: matches.parsed("speed").unwrap_or(Pace::default().speed),
            idle: matches.parsed::<f64>("idle").map(Duration::from_secs_f64),
        },
    }
}

pub fn replay(options: &Replay, output: impl Write) -> Result<(), Error> {
    let recording = fs::read(&options.file)
        .map_err(Error::Io)
        .and_then(|bytes| read(&bytes))
        .map_err(|error| Error::File(options.file.clone(), Box::new(error)))?;
    Ok(play(&recording, options.pace, output, thread::sleep)?)
}

struct Started<'a> {
    cast: Cast<File>,
    pty: Pty,
    output: File,
    input: File,
    raw: Raw<'a>,
}

fn begin<'a>(
    tty: &'a Tty,
    target: File,
    header: &Header,
    words: &[OsString],
    size: Size,
) -> Result<Started<'a>, Error> {
    let cast = Cast::new(target, header)?;
    let command = command(words, env::var_os("SHELL"));
    let name = command.get_program().to_owned();
    let pty = Pty::spawn(command, size).map_err(|error| Error::Start(name, error))?;
    Ok(Started {
        cast,
        output: pty.reader()?,
        input: pty.writer()?,
        pty,
        raw: tty.raw()?,
    })
}

pub fn record(arguments: &[OsString], open: impl FnOnce() -> io::Result<Tty>) -> Result<u8, Error> {
    let (file, words) = arguments
        .split_first()
        .ok_or_else(|| Error::Usage("record needs a file".into()))?;
    let tty = open().map_err(Error::Terminal)?;
    let size = Size::of(&tty)?;
    let target = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(file)
        .map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => Error::Exists(file.into()),
            _ => Error::File(file.into(), Box::new(Error::Io(error))),
        })?;
    let header = Header {
        width: size.cols,
        height: size.lines,
        timestamp: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs()),
        env: captured(CAPTURED.map(env::var_os)),
    };
    let Started {
        mut cast,
        mut pty,
        output,
        input,
        raw,
    } = begin(&tty, target, &header, words, size).inspect_err(|_| {
        fs::remove_file(file).ok();
    })?;
    let start = Instant::now();
    relay(
        Outer {
            keys: |buffer: &mut [u8]| raw.read_timeout(buffer, Some(TICK)),
            display: &raw,
            size: || Size::of(&tty),
            known: size,
        },
        Inner {
            output,
            input,
            resize: |size| pty.resize(size),
        },
        &mut cast,
        start,
    )?;
    drop(raw);
    cast.finish(start.elapsed())?;
    let status = pty.wait()?;
    writeln!(&tty, "recording saved to {}", Path::new(file).display())?;
    Ok(exit_code(status))
}
