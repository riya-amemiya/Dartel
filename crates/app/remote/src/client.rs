use std::fmt::{self, Write as _};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::frame::{self, Entry, Frame};
use crate::keys::{self, Identity, Lookup, PublicKey};
use crate::transport::{self, DEADLINE, Reader, SILENCE, Writer};

pub const CHOICES: usize = 9;
pub const NEW: u8 = b'0';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Open,
    Attach(u64),
}

#[derive(Debug)]
pub enum Error {
    Resolve(io::Error),
    Unreachable(io::Error),
    Timeout,
    Identity(keys::Error),
    Generate(transport::Error),
    Save(io::Error),
    Transport(transport::Error),
    Known(keys::Error),
    Changed {
        host: String,
        known: PublicKey,
        offered: PublicKey,
    },
    Frame(frame::Error),
    Host(String),
    Unexpected,
    Closed,
    Silent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Output(Vec<u8>),
    Exit(i32),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Resolve(error) => write!(formatter, "the host name does not resolve: {error}"),
            Error::Unreachable(error) => write!(formatter, "the host cannot be reached: {error}"),
            Error::Timeout => formatter.write_str("the host did not answer in time"),
            Error::Identity(error) => write!(
                formatter,
                "the identity file {} cannot be read: {error}",
                keys::IDENTITY
            ),
            Error::Generate(error) => write!(formatter, "no identity could be made: {error}"),
            Error::Save(error) => write!(
                formatter,
                "the identity file {} cannot be written: {error}",
                keys::IDENTITY
            ),
            Error::Transport(error) => error.fmt(formatter),
            Error::Known(error) => write!(
                formatter,
                "the file {} cannot be used: {error}",
                keys::KNOWN
            ),
            Error::Changed {
                host,
                known,
                offered,
            } => write!(
                formatter,
                "the key of {host} is {offered}, but {} holds {known} for it, so the connection was refused",
                keys::KNOWN
            ),
            Error::Frame(error) => error.fmt(formatter),
            Error::Host(message) => write!(formatter, "the host refused: {message}"),
            Error::Unexpected => formatter.write_str("the host sent a frame out of order"),
            Error::Closed => formatter.write_str("the host closed the connection"),
            Error::Silent => formatter.write_str("the host stopped answering"),
        }
    }
}

impl std::error::Error for Error {}

impl From<frame::Error> for Error {
    fn from(error: frame::Error) -> Error {
        Error::Frame(error)
    }
}

impl Target {
    #[must_use]
    pub fn name(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn left(end: Instant) -> Result<Duration, Error> {
    end.checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
        .ok_or(Error::Timeout)
}

fn reach(target: &Target, end: Instant) -> Result<TcpStream, Error> {
    let addresses = (target.host.as_str(), target.port)
        .to_socket_addrs()
        .map_err(Error::Resolve)?;
    let mut failure = io::Error::from(ErrorKind::AddrNotAvailable);
    for address in addresses {
        match TcpStream::connect_timeout(&address, left(end)?) {
            Ok(stream) => return Ok(stream),
            Err(error) if error.kind() == ErrorKind::TimedOut => return Err(Error::Timeout),
            Err(error) => failure = error,
        }
    }
    Err(Error::Unreachable(failure))
}

pub fn identity(directory: &Path) -> Result<Identity, Error> {
    if let Some(identity) = keys::read_identity(directory).map_err(Error::Identity)? {
        return Ok(identity);
    }
    let identity = Identity::generate().map_err(Error::Generate)?;
    keys::write_identity(directory, &identity).map_err(Error::Save)?;
    Ok(identity)
}

pub fn verify(directory: &Path, target: &Target, key: &PublicKey) -> Result<(), Error> {
    let host = target.name();
    match keys::read_known(directory)
        .map_err(Error::Known)?
        .lookup(&host, key)
    {
        Lookup::Same => Ok(()),
        Lookup::Unknown => keys::remember(directory, &host, key).map_err(Error::Known),
        Lookup::Changed(known) => Err(Error::Changed {
            host,
            known,
            offered: *key,
        }),
    }
}

pub fn dial(target: &Target, directory: &Path) -> Result<(Reader, Writer), Error> {
    dial_within(target, directory, DEADLINE, SILENCE)
}

pub fn dial_within(
    target: &Target,
    directory: &Path,
    deadline: Duration,
    silence: Duration,
) -> Result<(Reader, Writer), Error> {
    let end = Instant::now() + deadline;
    let identity = identity(directory)?;
    let stream = reach(target, end)?;
    let spare = stream
        .try_clone()
        .map_err(|error| Error::Transport(error.into()))?;
    let (channel, key) =
        transport::connect_within(stream, &identity, left(end)?).map_err(|error| match error {
            transport::Error::Timeout => Error::Timeout,
            error => Error::Transport(error),
        })?;
    verify(directory, target, &key)?;
    spare
        .set_read_timeout(Some(silence))
        .and_then(|()| spare.set_write_timeout(Some(silence)))
        .map_err(|error| Error::Transport(error.into()))?;
    Ok(channel.split())
}

fn failure(error: frame::Error) -> Error {
    match error {
        frame::Error::Closed => Error::Closed,
        frame::Error::Io(error) if error.kind() == ErrorKind::WouldBlock => Error::Silent,
        error => Error::Frame(error),
    }
}

fn answer(mut reader: impl Read) -> Result<Frame, Error> {
    loop {
        match frame::read(&mut reader).map_err(failure)? {
            Frame::Alive => {}
            Frame::Error(message) => return Err(Error::Host(message)),
            frame => return Ok(frame),
        }
    }
}

pub fn alive(writer: impl Write) -> Result<(), Error> {
    frame::write(writer, &Frame::Alive).map_err(failure)
}

pub fn sessions(reader: impl Read, writer: impl Write) -> Result<Vec<Entry>, Error> {
    frame::write(writer, &Frame::List).map_err(failure)?;
    match answer(reader)? {
        Frame::Sessions(entries) => Ok(entries
            .into_iter()
            .filter(|entry| !entry.attached)
            .collect()),
        _ => Err(Error::Unexpected),
    }
}

pub fn start(
    reader: impl Read,
    writer: impl Write,
    choice: Choice,
    cols: u16,
    rows: u16,
) -> Result<u64, Error> {
    frame::write(
        writer,
        &match choice {
            Choice::Open => Frame::Open { cols, rows },
            Choice::Attach(id) => Frame::Attach { id, cols, rows },
        },
    )
    .map_err(failure)?;
    match answer(reader)? {
        Frame::Attached { id } => Ok(id),
        _ => Err(Error::Unexpected),
    }
}

pub fn next(reader: impl Read) -> Result<Event, Error> {
    match answer(reader)? {
        Frame::Snapshot(bytes) | Frame::Output(bytes) => Ok(Event::Output(bytes)),
        Frame::Exit { status } => Ok(Event::Exit(status)),
        _ => Err(Error::Unexpected),
    }
}

fn plain(title: &str) -> String {
    title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[must_use]
pub fn menu(target: &Target, entries: &[Entry]) -> String {
    let mut text = format!("Detached sessions on {}\r\n\r\n", plain(&target.name()));
    for (entry, number) in entries.iter().take(CHOICES).zip(1..) {
        let _ = write!(text, "  {number}  {}\r\n", plain(&entry.title));
    }
    let _ = write!(
        text,
        "  {}  a new shell\r\n\r\nPress a number to choose.\r\n",
        char::from(NEW)
    );
    text
}

#[must_use]
pub fn choice(entries: &[Entry], key: u8) -> Option<Choice> {
    match key {
        NEW => Some(Choice::Open),
        b'1'..=b'9' => entries
            .iter()
            .take(CHOICES)
            .nth(usize::from(key - b'1'))
            .map(|entry| Choice::Attach(entry.id)),
        _ => None,
    }
}
