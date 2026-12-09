use std::borrow::Cow;
use std::fmt;
use std::io::{self, ErrorKind, Read, Write};
use std::str;

pub const LIMIT: u32 = 1 << 24;

const LIST: u8 = 0x01;
const OPEN: u8 = 0x02;
const ATTACH: u8 = 0x03;
const INPUT: u8 = 0x04;
const RESIZE: u8 = 0x05;
const DETACH: u8 = 0x06;
const KILL: u8 = 0x07;
const ALIVE: u8 = 0x08;
const SESSIONS: u8 = 0x81;
const ATTACHED: u8 = 0x82;
const SNAPSHOT: u8 = 0x83;
const OUTPUT: u8 = 0x84;
const EXIT: u8 = 0x85;
const ERROR: u8 = 0x86;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub title: String,
    pub attached: bool,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    List,
    Open { cols: u16, rows: u16 },
    Attach { id: u64, cols: u16, rows: u16 },
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Detach,
    Kill { id: u64 },
    Alive,
    Sessions(Vec<Entry>),
    Attached { id: u64 },
    Snapshot(Vec<u8>),
    Output(Vec<u8>),
    Exit { status: i32 },
    Error(String),
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Closed,
    Truncated,
    Oversized(usize),
    Kind(u8),
    Body(u8),
    Text,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => error.fmt(formatter),
            Error::Closed => formatter.write_str("the stream ended between frames"),
            Error::Truncated => formatter.write_str("the stream ended inside a frame"),
            Error::Oversized(length) => write!(
                formatter,
                "the frame body of {length} bytes is longer than {LIMIT} bytes"
            ),
            Error::Kind(kind) => write!(formatter, "the frame kind {kind:#04x} is unknown"),
            Error::Body(kind) => write!(
                formatter,
                "the body of a frame of kind {kind:#04x} does not match its fields"
            ),
            Error::Text => formatter.write_str("a text field is not UTF-8"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

fn text(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
}

impl Frame {
    fn kind(&self) -> u8 {
        match self {
            Frame::List => LIST,
            Frame::Open { .. } => OPEN,
            Frame::Attach { .. } => ATTACH,
            Frame::Input(_) => INPUT,
            Frame::Resize { .. } => RESIZE,
            Frame::Detach => DETACH,
            Frame::Kill { .. } => KILL,
            Frame::Alive => ALIVE,
            Frame::Sessions(_) => SESSIONS,
            Frame::Attached { .. } => ATTACHED,
            Frame::Snapshot(_) => SNAPSHOT,
            Frame::Output(_) => OUTPUT,
            Frame::Exit { .. } => EXIT,
            Frame::Error(_) => ERROR,
        }
    }

    fn body(&self) -> Cow<'_, [u8]> {
        match self {
            Frame::List | Frame::Detach | Frame::Alive => Cow::Borrowed(&[]),
            Frame::Open { cols, rows } | Frame::Resize { cols, rows } => {
                Cow::Owned([cols.to_le_bytes(), rows.to_le_bytes()].concat())
            }
            Frame::Attach { id, cols, rows } => Cow::Owned(
                [
                    id.to_le_bytes().as_slice(),
                    &cols.to_le_bytes(),
                    &rows.to_le_bytes(),
                ]
                .concat(),
            ),
            Frame::Input(bytes) | Frame::Snapshot(bytes) | Frame::Output(bytes) => {
                Cow::Borrowed(bytes)
            }
            Frame::Kill { id } | Frame::Attached { id } => Cow::Owned(id.to_le_bytes().to_vec()),
            Frame::Sessions(entries) => Cow::Owned(
                (entries.len() as u32)
                    .to_le_bytes()
                    .into_iter()
                    .chain(entries.iter().flat_map(|entry| {
                        [
                            entry.id.to_le_bytes().as_slice(),
                            &text(&entry.title),
                            &[u8::from(entry.attached), u8::from(entry.running)],
                        ]
                        .concat()
                    }))
                    .collect(),
            ),
            Frame::Exit { status } => Cow::Owned(status.to_le_bytes().to_vec()),
            Frame::Error(message) => Cow::Borrowed(message.as_bytes()),
        }
    }
}

struct Fields<'a> {
    bytes: &'a [u8],
    kind: u8,
}

impl<'a> Fields<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        let (taken, rest) = self
            .bytes
            .split_at_checked(count)
            .ok_or(Error::Body(self.kind))?;
        self.bytes = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (taken, rest) = self
            .bytes
            .split_first_chunk::<N>()
            .ok_or(Error::Body(self.kind))?;
        self.bytes = rest;
        Ok(*taken)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, Error> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    fn i32(&mut self) -> Result<i32, Error> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn flag(&mut self) -> Result<bool, Error> {
        match self.array()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(Error::Body(self.kind)),
        }
    }

    fn text(&mut self) -> Result<String, Error> {
        let length = self.u32()? as usize;
        Ok(str::from_utf8(self.take(length)?)
            .map_err(|_| Error::Text)?
            .to_owned())
    }

    fn entry(&mut self) -> Result<Entry, Error> {
        Ok(Entry {
            id: self.u64()?,
            title: self.text()?,
            attached: self.flag()?,
            running: self.flag()?,
        })
    }

    fn end(self, frame: Frame) -> Result<Frame, Error> {
        if self.bytes.is_empty() {
            Ok(frame)
        } else {
            Err(Error::Body(self.kind))
        }
    }
}

fn decode(kind: u8, body: Vec<u8>) -> Result<Frame, Error> {
    match kind {
        INPUT => return Ok(Frame::Input(body)),
        SNAPSHOT => return Ok(Frame::Snapshot(body)),
        OUTPUT => return Ok(Frame::Output(body)),
        ERROR => {
            return String::from_utf8(body)
                .map(Frame::Error)
                .map_err(|_| Error::Text);
        }
        _ => {}
    }
    let mut fields = Fields { bytes: &body, kind };
    let frame = match kind {
        LIST => Frame::List,
        OPEN => Frame::Open {
            cols: fields.u16()?,
            rows: fields.u16()?,
        },
        ATTACH => Frame::Attach {
            id: fields.u64()?,
            cols: fields.u16()?,
            rows: fields.u16()?,
        },
        RESIZE => Frame::Resize {
            cols: fields.u16()?,
            rows: fields.u16()?,
        },
        DETACH => Frame::Detach,
        KILL => Frame::Kill { id: fields.u64()? },
        ALIVE => Frame::Alive,
        SESSIONS => {
            let count = fields.u32()?;
            Frame::Sessions(
                (0..count)
                    .map(|_| fields.entry())
                    .collect::<Result<_, _>>()?,
            )
        }
        ATTACHED => Frame::Attached { id: fields.u64()? },
        EXIT => Frame::Exit {
            status: fields.i32()?,
        },
        _ => return Err(Error::Kind(kind)),
    };
    fields.end(frame)
}

fn exact(reader: &mut impl Read, buffer: &mut [u8], ended: Error) -> Result<(), Error> {
    reader.read_exact(buffer).map_err(|error| {
        if error.kind() == ErrorKind::UnexpectedEof {
            ended
        } else {
            Error::Io(error)
        }
    })
}

pub fn write(mut writer: impl Write, frame: &Frame) -> Result<(), Error> {
    let body = frame.body();
    let length = u32::try_from(body.len())
        .ok()
        .filter(|length| *length <= LIMIT)
        .ok_or(Error::Oversized(body.len()))?;
    let [first, second, third, fourth] = length.to_le_bytes();
    writer.write_all(&[frame.kind(), first, second, third, fourth])?;
    writer.write_all(&body)?;
    writer.flush()?;
    Ok(())
}

pub fn read(mut reader: impl Read) -> Result<Frame, Error> {
    let mut kind = [0];
    exact(&mut reader, &mut kind, Error::Closed)?;
    let mut length = [0; 4];
    exact(&mut reader, &mut length, Error::Truncated)?;
    let length = u32::from_le_bytes(length);
    if length > LIMIT {
        return Err(Error::Oversized(length as usize));
    }
    let mut body = Vec::new();
    reader.take(u64::from(length)).read_to_end(&mut body)?;
    if body.len() < length as usize {
        return Err(Error::Truncated);
    }
    decode(kind[0], body)
}
