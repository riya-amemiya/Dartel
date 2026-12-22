use std::ffi::OsString;
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

pub const LIMIT: u32 = 1 << 20;

const HEADER: usize = 5;
const NEW: u8 = 1;
const ATTACH: u8 = 2;
const LIST: u8 = 3;
const KILL: u8 = 4;
const INPUT: u8 = 5;
const RESIZE: u8 = 6;
const OUTPUT: u8 = 7;
const END: u8 = 8;
const OPEN: u8 = 9;
const READ: u8 = 10;
const SEND: u8 = 11;
const WAIT: u8 = 12;
const EXPIRED: u8 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Detached,
    Exited,
    Refused,
    Answered,
}

const ENDINGS: [Ending; 4] = [
    Ending::Detached,
    Ending::Exited,
    Ending::Refused,
    Ending::Answered,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    Screen,
    Lines(u32),
    Output,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    New {
        cols: u16,
        rows: u16,
        name: String,
        directory: PathBuf,
    },
    Attach {
        cols: u16,
        rows: u16,
        name: String,
    },
    List,
    Kill {
        name: String,
    },
    Input(Vec<u8>),
    Resize {
        cols: u16,
        rows: u16,
    },
    Output(Vec<u8>),
    End {
        ending: Ending,
        text: String,
    },
    Open {
        cols: u16,
        rows: u16,
        name: String,
        directory: PathBuf,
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
        timeout: Option<u64>,
    },
    Expired,
}

impl Ending {
    fn code(self) -> u8 {
        match self {
            Ending::Detached => 0,
            Ending::Exited => 1,
            Ending::Refused => 2,
            Ending::Answered => 3,
        }
    }
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason)
}

fn size(out: &mut Vec<u8>, cols: u16, rows: u16) {
    out.extend_from_slice(&cols.to_be_bytes());
    out.extend_from_slice(&rows.to_be_bytes());
}

fn part(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

#[must_use]
pub fn encode(message: &Message) -> Vec<u8> {
    let mut out = vec![0; HEADER];
    let kind = match message {
        Message::New {
            cols,
            rows,
            name,
            directory,
        } => {
            size(&mut out, *cols, *rows);
            let name = &name.as_bytes()[..name.len().min(usize::from(u16::MAX))];
            out.extend_from_slice(&(name.len() as u16).to_be_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(directory.as_os_str().as_bytes());
            NEW
        }
        Message::Attach { cols, rows, name } => {
            size(&mut out, *cols, *rows);
            out.extend_from_slice(name.as_bytes());
            ATTACH
        }
        Message::List => LIST,
        Message::Kill { name } => {
            out.extend_from_slice(name.as_bytes());
            KILL
        }
        Message::Input(bytes) => {
            out.extend_from_slice(bytes);
            INPUT
        }
        Message::Resize { cols, rows } => {
            size(&mut out, *cols, *rows);
            RESIZE
        }
        Message::Output(bytes) => {
            out.extend_from_slice(bytes);
            OUTPUT
        }
        Message::End { ending, text } => {
            out.push(ending.code());
            out.extend_from_slice(text.as_bytes());
            END
        }
        Message::Open {
            cols,
            rows,
            name,
            directory,
            input,
        } => {
            size(&mut out, *cols, *rows);
            part(&mut out, name.as_bytes());
            part(&mut out, directory.as_os_str().as_bytes());
            out.extend_from_slice(input);
            OPEN
        }
        Message::Read { name, take } => {
            let (code, lines) = match take {
                Take::Screen => (0, 0),
                Take::Lines(lines) => (1, *lines),
                Take::Output => (2, 0),
            };
            out.push(code);
            out.extend_from_slice(&lines.to_be_bytes());
            out.extend_from_slice(name.as_bytes());
            READ
        }
        Message::Send { name, bytes } => {
            part(&mut out, name.as_bytes());
            out.extend_from_slice(bytes);
            SEND
        }
        Message::Wait { name, timeout } => {
            out.push(u8::from(timeout.is_some()));
            out.extend_from_slice(&timeout.unwrap_or_default().to_be_bytes());
            out.extend_from_slice(name.as_bytes());
            WAIT
        }
        Message::Expired => EXPIRED,
    };
    let length = (out.len() - HEADER) as u32;
    out[0] = kind;
    out[1..HEADER].copy_from_slice(&length.to_be_bytes());
    out
}

pub fn write(mut writer: impl Write, message: &Message) -> io::Result<()> {
    writer.write_all(&encode(message))?;
    writer.flush()
}

pub fn read(mut reader: impl Read) -> io::Result<Message> {
    let mut header = [0; HEADER];
    reader.read_exact(&mut header)?;
    let [kind, length @ ..] = header;
    let length = u32::from_be_bytes(length);
    if length > LIMIT {
        return Err(invalid("a message is longer than the limit"));
    }
    let mut payload = vec![0; length as usize];
    reader.read_exact(&mut payload)?;
    decode(kind, payload)
}

fn sized(payload: &[u8]) -> io::Result<(u16, u16, &[u8])> {
    match payload {
        [c0, c1, r0, r1, rest @ ..] => Ok((
            u16::from_be_bytes([*c0, *c1]),
            u16::from_be_bytes([*r0, *r1]),
            rest,
        )),
        _ => Err(invalid("a message is shorter than its size")),
    }
}

fn parted(payload: &[u8]) -> io::Result<(&[u8], &[u8])> {
    let (length, rest) = payload
        .split_first_chunk::<4>()
        .ok_or_else(|| invalid("a message is shorter than the length of its part"))?;
    rest.split_at_checked(u32::from_be_bytes(*length) as usize)
        .ok_or_else(|| invalid("a part is longer than its message"))
}

fn text(bytes: Vec<u8>) -> io::Result<String> {
    String::from_utf8(bytes).map_err(|_| invalid("a name or a text is not UTF-8"))
}

fn decode(kind: u8, payload: Vec<u8>) -> io::Result<Message> {
    Ok(match kind {
        NEW => {
            let (cols, rows, rest) = sized(&payload)?;
            let (length, rest) = rest
                .split_first_chunk::<2>()
                .ok_or_else(|| invalid("a new session has no name length"))?;
            let (name, directory) = rest
                .split_at_checked(usize::from(u16::from_be_bytes(*length)))
                .ok_or_else(|| invalid("a name is longer than its message"))?;
            Message::New {
                cols,
                rows,
                name: text(name.to_vec())?,
                directory: PathBuf::from(OsString::from_vec(directory.to_vec())),
            }
        }
        ATTACH => {
            let (cols, rows, name) = sized(&payload)?;
            Message::Attach {
                cols,
                rows,
                name: text(name.to_vec())?,
            }
        }
        LIST => Message::List,
        KILL => Message::Kill {
            name: text(payload)?,
        },
        INPUT => Message::Input(payload),
        RESIZE => {
            let (cols, rows, _) = sized(&payload)?;
            Message::Resize { cols, rows }
        }
        OUTPUT => Message::Output(payload),
        END => {
            let (&code, rest) = payload
                .split_first()
                .ok_or_else(|| invalid("an end has no ending"))?;
            Message::End {
                ending: ENDINGS
                    .get(usize::from(code))
                    .copied()
                    .ok_or_else(|| invalid("an ending is unknown"))?,
                text: text(rest.to_vec())?,
            }
        }
        OPEN => {
            let (cols, rows, rest) = sized(&payload)?;
            let (name, rest) = parted(rest)?;
            let (directory, input) = parted(rest)?;
            Message::Open {
                cols,
                rows,
                name: text(name.to_vec())?,
                directory: PathBuf::from(OsString::from_vec(directory.to_vec())),
                input: input.to_vec(),
            }
        }
        READ => {
            let (&[code, ref lines @ ..], name) = payload
                .split_first_chunk::<5>()
                .ok_or_else(|| invalid("a read names no text"))?;
            Message::Read {
                name: text(name.to_vec())?,
                take: match code {
                    0 => Take::Screen,
                    1 => Take::Lines(u32::from_be_bytes(*lines)),
                    2 => Take::Output,
                    _ => return Err(invalid("a read asks for an unknown text")),
                },
            }
        }
        SEND => {
            let (name, bytes) = parted(&payload)?;
            Message::Send {
                name: text(name.to_vec())?,
                bytes: bytes.to_vec(),
            }
        }
        WAIT => {
            let (&[limited, ref timeout @ ..], name) = payload
                .split_first_chunk::<9>()
                .ok_or_else(|| invalid("a wait has no timeout"))?;
            Message::Wait {
                name: text(name.to_vec())?,
                timeout: (limited != 0).then_some(u64::from_be_bytes(*timeout)),
            }
        }
        EXPIRED => Message::Expired,
        _ => return Err(invalid("a message is of no known kind")),
    })
}
