#![cfg(unix)]

use std::fmt::{self, Write as _};
use std::io::{self, Read, Write};
use std::os::fd::AsFd;

use dartel_tty::Tty;
use rustix::termios::isatty;

pub const INSTRUCTIONS: &str =
    "Press keys to see the bytes they send. Press Ctrl+C or Ctrl+D to quit.\n";
pub const PUSH: &[u8] = b"\x1b[>8u";
pub const POP: &[u8] = b"\x1b[<1u";

const CONTROL: u32 = 4;
const LOCKS: u32 = 64 | 128;

#[derive(Debug)]
pub enum Error {
    Terminal,
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Terminal => formatter.write_str("standard input is not a terminal"),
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

#[must_use]
pub fn format(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, &byte| {
        match byte {
            b'\\' => text.push_str("\\\\"),
            b'!'..=b'~' => text.push(char::from(byte)),
            _ => {
                write!(text, "\\x{byte:02x}").ok();
            }
        }
        text
    })
}

fn kitty_control(bytes: &[u8]) -> Option<u32> {
    let body = std::str::from_utf8(bytes.strip_prefix(b"\x1b[")?.strip_suffix(b"u")?).ok()?;
    let (code, modifiers) = body.split_once(';')?;
    let modifiers = modifiers.parse::<u32>().ok()?.checked_sub(1)?;
    (modifiers & !LOCKS == CONTROL).then_some(code.parse().ok()?)
}

#[must_use]
pub fn is_exit(bytes: &[u8]) -> bool {
    matches!(bytes, [0x03 | 0x04]) || matches!(kitty_control(bytes), Some(99 | 100))
}

pub fn session(kitty: bool, mut input: impl Read, mut output: impl Write) -> io::Result<()> {
    if kitty {
        output.write_all(PUSH)?;
        output.flush()?;
    }
    let outcome = echo(&mut input, &mut output);
    if kitty {
        output.write_all(POP)?;
        output.flush()?;
    }
    outcome
}

fn echo(input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    let mut buffer = [0; 256];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        let bytes = &buffer[..count];
        output.write_all(format!("{}\r\n", format(bytes)).as_bytes())?;
        output.flush()?;
        if is_exit(bytes) {
            return Ok(());
        }
    }
}

pub fn run(
    input: impl AsFd,
    open: impl FnOnce() -> io::Result<Tty>,
    kitty: bool,
) -> Result<(), Error> {
    if !isatty(input) {
        return Err(Error::Terminal);
    }
    let tty = open()?;
    (&tty).write_all(INSTRUCTIONS.as_bytes())?;
    let raw = tty.raw()?;
    Ok(session(kitty, &raw, &raw)?)
}
