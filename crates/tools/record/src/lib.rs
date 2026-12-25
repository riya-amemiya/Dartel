#![cfg(unix)]

mod cast;
mod play;
mod reader;
mod relay;

use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dartel_pty::{Pty, Size, Starter, user_shell};
use dartel_tty::{Raw, Tty};
use hc_internal::args::{Reader, Token};

pub use cast::{Cast, Header, decode, event_line, header_line, quote, seconds};
pub use play::{Pace, pause, play};
pub use reader::{Event, Kind, Recording, read};
pub use relay::{Inner, Outer, relay};

pub const TICK: Duration = Duration::from_millis(100);
pub const VARIABLE: &str = "DARTEL_RECORD";
const CAPTURED: [&str; 2] = ["SHELL", "TERM"];

pub const RECORD_HELP: &str = r"Usage: dartel record FILE [COMMAND...]

Run the shell named by SHELL, or COMMAND with its arguments, in a pseudo
terminal of its own with the size of this terminal, and save what it prints to
FILE. Without SHELL, /bin/zsh starts on macOS and /bin/sh on Linux. No running
Dartel is needed.

While the shell runs, this terminal is in raw mode. Every key goes to the
shell, Ctrl+C and Ctrl+Z included, and everything the shell prints goes to this
terminal and to FILE. The recording ends when the shell exits, and a resize of
this terminal reaches the shell and FILE. The keys are not recorded.

DARTEL_RECORD is 1 in the shell, and dartel icat then sends each image in the
output, so that FILE holds the image itself.

FILE is in the asciicast v2 format of asciinema, so asciinema plays it too, and
dartel replay plays it in a terminal. An existing FILE is never replaced.

Options:
  --help  Print this help, when it comes before FILE

Exit status:
  The exit status of the shell, or 128 plus the number of the signal that ended
  it. 1 when FILE exists, the command cannot start, or the terminal cannot be
  opened, with one line on standard error.
";

pub const REPLAY_HELP: &str = r"Usage: dartel replay FILE [--speed N] [--idle SECONDS]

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
  --              End the options, so FILE can start with --
  --help          Print this help

Exit status:
  0  The recording was played
  1  The file cannot be read, is not a recording, or an argument is wrong, with
     one line on standard error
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
    let (program, arguments) = words
        .split_first()
        .map_or((user_shell(shell), &[][..]), |(program, arguments)| {
            (program.clone(), arguments)
        });
    let mut command = Command::new(program);
    command.args(arguments).env(VARIABLE, "1");
    command
}

fn number(option: &str, value: Option<&OsStr>) -> Result<f64, Error> {
    let value = value.ok_or_else(|| Error::Usage(format!("`--{option}` needs a value")))?;
    value
        .to_str()
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|number| number.is_finite() && *number >= 0.0)
        .ok_or_else(|| {
            Error::Usage(format!(
                "`{}` is not a value of --{option}",
                value.to_string_lossy()
            ))
        })
}

pub fn replay_options(arguments: &[OsString]) -> Result<Option<Replay>, Error> {
    let mut file = None;
    let mut pace = Pace::default();
    let mut reader = Reader::new(arguments);
    while let Some(token) = reader.next() {
        let word = reader.word().unwrap_or_default();
        match token {
            Ok(Token::Long(name)) => match (name, reader.attached()) {
                ("speed", None) => {
                    pace.speed = Some(number("speed", reader.value().as_deref())?)
                        .filter(|speed| *speed > 0.0)
                        .ok_or_else(|| Error::Usage("the speed is not above zero".into()))?;
                }
                ("idle", None) => {
                    pace.idle = Some(Duration::from_secs_f64(number(
                        "idle",
                        reader.value().as_deref(),
                    )?));
                }
                ("help", None) => return Ok(None),
                _ => {
                    return Err(Error::Usage(format!(
                        "`{}` is not an option of replay",
                        word.to_string_lossy()
                    )));
                }
            },
            _ if file.is_some() => {
                return Err(Error::Usage("replay takes one file".into()));
            }
            _ => {
                reader.attached();
                file = Some(PathBuf::from(word));
            }
        }
    }
    Ok(Some(Replay {
        file: file.ok_or_else(|| Error::Usage("replay needs a file".into()))?,
        pace,
    }))
}

pub fn replay(arguments: &[OsString], mut output: impl Write) -> Result<(), Error> {
    let Some(options) = replay_options(arguments)? else {
        return Ok(output.write_all(REPLAY_HELP.as_bytes())?);
    };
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
    starter: &Starter,
    words: &[OsString],
    size: Size,
) -> Result<Started<'a>, Error> {
    let cast = Cast::new(target, header)?;
    let command = command(words, env::var_os("SHELL"));
    let name = command.get_program().to_owned();
    let mut program = starter.command(&name);
    program.command.args(command.get_args());
    let pty = Pty::spawn(&program, size).map_err(|error| Error::Start(name, error))?;
    Ok(Started {
        cast,
        output: pty.reader()?,
        input: pty.writer()?,
        pty,
        raw: tty.raw()?,
    })
}

pub fn record(
    arguments: &[OsString],
    starter: &Starter,
    open: impl FnOnce() -> io::Result<Tty>,
) -> Result<u8, Error> {
    let (file, words) = arguments
        .split_first()
        .ok_or_else(|| Error::Usage("record needs a file".into()))?;
    starter.prepare();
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
        cast,
        mut pty,
        output,
        input,
        raw,
    } = begin(&tty, target, &header, starter, words, size).inspect_err(|_| {
        fs::remove_file(file).ok();
    })?;
    let start = Instant::now();
    let mut keys = raw.keys(TICK)?;
    let window = keys.try_clone()?;
    let inner = pty.writer()?;
    let cast = relay(
        Outer {
            keys: move |buffer: &mut [u8]| keys.read(buffer),
            display: &raw,
            size: move || Size::of(&window),
            known: size,
        },
        Inner {
            output,
            input,
            resize: move |size: Size| size.apply(&inner),
        },
        cast,
        start,
    )?;
    drop(raw);
    cast.finish(start.elapsed())?;
    let status = pty.wait()?;
    writeln!(&tty, "recording saved to {}", Path::new(file).display())?;
    Ok(exit_code(status))
}
