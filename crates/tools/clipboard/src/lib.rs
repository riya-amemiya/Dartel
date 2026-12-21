#![cfg(unix)]

use std::fmt;
use std::io::{self, Read, Write};
use std::time::Duration;

use dartel_tty::{Raw, Tty};
use dartel_vt::MAX_OSC_BYTES;

pub const QUERY: &[u8] = b"\x1b]52;c;?\x1b\\";
pub const TIMEOUT: Duration = Duration::from_secs(2);
pub const MAX_INPUT: usize = (MAX_OSC_BYTES - b"52;c;".len()) / 4 * 3;
pub const STRAY: &str =
    "dartel: dropped input that arrived around the clipboard reply, such as typed keys\n";

const HEAD: &[u8] = b"\x1b]52;c;";
const INTRODUCER: &[u8] = b"\x1b]";
const START: &[u8] = b"\x1b]52;";
const END: &[u8] = b"\x1b\\";

#[derive(Debug)]
pub enum Error {
    TooLong,
    NotUtf8,
    NoAnswer,
    Damaged,
    LongReply,
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooLong => write!(
                formatter,
                "the input is longer than {MAX_INPUT} bytes, the most that one clipboard sequence carries"
            ),
            Error::NotUtf8 => formatter.write_str("the input is not UTF-8 text"),
            Error::NoAnswer => formatter.write_str(
                "the terminal did not answer the clipboard query, and it must allow programs to read the clipboard",
            ),
            Error::Damaged => {
                formatter.write_str("the terminal answered the clipboard query with damaged data")
            }
            Error::LongReply => write!(
                formatter,
                "the terminal answered the clipboard query with an OSC string longer than {MAX_OSC_BYTES} bytes"
            ),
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

#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub data: Vec<u8>,
    pub stray: usize,
}

pub fn encode(input: impl Read) -> Result<Vec<u8>, Error> {
    let mut text = Vec::new();
    input.take(MAX_INPUT as u64 + 1).read_to_end(&mut text)?;
    if text.len() > MAX_INPUT {
        return Err(Error::TooLong);
    }
    let text = std::str::from_utf8(&text).map_err(|_| Error::NotUtf8)?;
    Ok([
        HEAD,
        hc_internal::base64::encode(text.as_bytes()).as_slice(),
        END,
    ]
    .concat())
}

pub fn copy(input: impl Read, open: impl FnOnce() -> io::Result<Tty>) -> Result<(), Error> {
    let sequence = encode(input)?;
    let tty = open()?;
    (&tty).write_all(&sequence)?;
    (&tty).flush()?;
    Ok(())
}

#[derive(Default)]
struct Scan {
    bytes: Vec<u8>,
    stray: usize,
    started: bool,
    checked: usize,
}

impl Scan {
    fn drop_front(&mut self, count: usize) {
        self.bytes.drain(..count);
        self.stray += count;
    }

    fn feed(&mut self, chunk: &[u8]) -> Result<Option<Reply>, Error> {
        self.bytes.extend_from_slice(chunk);
        if !self.started {
            let Some(offset) = self
                .bytes
                .windows(START.len())
                .position(|window| window == START)
            else {
                self.drop_front(self.bytes.len().saturating_sub(START.len() - 1));
                return Ok(None);
            };
            self.drop_front(offset);
            self.started = true;
            self.checked = START.len();
        }
        while let Some(offset) = self.bytes[self.checked..]
            .iter()
            .position(|&byte| matches!(byte, 0x07 | 0x1b))
        {
            let at = self.checked + offset;
            match (self.bytes[at], self.bytes.get(at + 1)) {
                (0x07, _) => return self.reply(at, at + 1).map(Some),
                (_, Some(b'\\')) => return self.reply(at, at + 2).map(Some),
                (_, None) => {
                    self.checked = at;
                    return self.within().map(|()| None);
                }
                (_, Some(_)) => self.checked = at + 1,
            }
        }
        self.checked = self.bytes.len();
        self.within().map(|()| None)
    }

    fn within(&self) -> Result<(), Error> {
        if self.checked - INTRODUCER.len() > MAX_OSC_BYTES {
            Err(Error::LongReply)
        } else {
            Ok(())
        }
    }

    fn reply(&mut self, close: usize, end: usize) -> Result<Reply, Error> {
        self.checked = close;
        self.within()?;
        let body = &self.bytes[START.len()..close];
        let split = body
            .iter()
            .position(|&byte| byte == b';')
            .ok_or(Error::Damaged)?;
        Ok(Reply {
            data: hc_internal::base64::decode(&body[split + 1..]).map_err(|_| Error::Damaged)?,
            stray: self.stray + self.bytes.len() - end,
        })
    }
}

pub fn receive(mut input: impl Read) -> Result<Reply, Error> {
    let mut buffer = [0; 4096];
    let mut scan = Scan::default();
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            return Err(Error::NoAnswer);
        }
        if let Some(reply) = scan.feed(&buffer[..count])? {
            return Ok(reply);
        }
    }
}

struct Waiting<'a, 'b> {
    raw: &'a Raw<'b>,
    timeout: Duration,
}

impl Read for Waiting<'_, '_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.raw.read_timeout(buffer, Some(self.timeout))
    }
}

fn ask(tty: &Tty, timeout: Duration) -> Result<Reply, Error> {
    let raw = tty.raw()?;
    (&raw).write_all(QUERY)?;
    (&raw).flush()?;
    receive(Waiting { raw: &raw, timeout })
}

pub fn paste(
    open: impl FnOnce() -> io::Result<Tty>,
    timeout: Duration,
    mut output: impl Write,
    mut errors: impl Write,
) -> Result<(), Error> {
    let reply = ask(&open()?, timeout)?;
    output.write_all(&reply.data)?;
    output.flush()?;
    if reply.stray > 0 {
        errors.write_all(STRAY.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_that_never_start_a_reply_keep_less_than_an_introducer() {
        let mut scan = Scan::default();
        for _ in 0..1024 {
            assert_eq!(scan.feed(&[b'k'; 4096]).unwrap(), None);
            assert!(scan.bytes.len() < START.len());
        }
        assert_eq!(scan.stray + scan.bytes.len(), 1024 * 4096);
    }

    #[test]
    fn partial_introducer_at_the_end_of_a_read_is_kept() {
        let mut scan = Scan::default();
        assert_eq!(scan.feed(b"keys\x1b]52").unwrap(), None);
        assert_eq!(scan.bytes, b"\x1b]52");
    }
}
