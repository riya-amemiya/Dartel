use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use super::{Connecting, Opening, Outcome, Reply, Report, Request, Running, Splitting, Until};

const BACKGROUND: &[u8] = b"open-background";

fn number<T: std::str::FromStr>(field: &[u8]) -> Option<T> {
    str::from_utf8(field).ok()?.parse().ok()
}

fn optional<T: std::str::FromStr>(field: &[u8]) -> Result<Option<T>, ()> {
    if field.is_empty() {
        Ok(None)
    } else {
        number(field).map(Some).ok_or(())
    }
}

fn digits(value: Option<impl ToString>) -> Vec<u8> {
    value.map_or_default(|value| value.to_string().into_bytes())
}

fn milliseconds(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn millis(value: Option<Duration>) -> Vec<u8> {
    digits(value.map(milliseconds))
}

fn duration(field: &[u8]) -> Result<Option<Duration>, ()> {
    Ok(optional(field)?.map(Duration::from_millis))
}

fn path(directory: Option<&PathBuf>) -> Vec<u8> {
    directory.map_or_default(|directory| directory.as_os_str().as_bytes().to_vec())
}

fn directory(field: &[u8]) -> Option<PathBuf> {
    (!field.is_empty()).then(|| PathBuf::from(OsStr::from_bytes(field)))
}

#[must_use]
pub fn field(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

impl Request {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let fields = match self {
            Request::List => vec![b"list".to_vec()],
            Request::Stats => vec![b"stats".to_vec()],
            Request::Read { id, lines } => {
                vec![b"read".to_vec(), digits(Some(id)), digits(lines.as_ref())]
            }
            Request::Output { id } => vec![b"output".to_vec(), digits(Some(id))],
            Request::Command { id, number } => {
                vec![b"command".to_vec(), digits(Some(id)), digits(Some(number))]
            }
            Request::Screen { id } => vec![b"screen".to_vec(), digits(Some(id))],
            Request::Visible { id } => vec![b"visible".to_vec(), digits(Some(id))],
            Request::Selection { id } => vec![b"selection".to_vec(), digits(id.as_ref())],
            Request::Position { id, lines } => vec![
                b"position".to_vec(),
                digits(Some(id)),
                digits(lines.as_ref()),
            ],
            Request::Since { id, position } => {
                vec![b"since".to_vec(), digits(Some(id)), digits(Some(position))]
            }
            Request::History { id } => vec![b"history".to_vec(), digits(Some(id))],
            Request::Screenshot { id } => vec![b"screenshot".to_vec(), digits(Some(id))],
            Request::Send { id, text } => vec![b"send".to_vec(), digits(Some(id)), text.clone()],
            Request::Keys { id, keys } => [b"keys".to_vec(), digits(Some(id))]
                .into_iter()
                .chain(keys.iter().map(|key| key.to_string().into_bytes()))
                .collect(),
            Request::Paste { id, text, enter } => vec![
                b"paste".to_vec(),
                digits(Some(id)),
                digits(Some(u8::from(*enter))),
                text.as_bytes().to_vec(),
            ],
            Request::Open(opening) => vec![
                if opening.background {
                    BACKGROUND.to_vec()
                } else {
                    b"open".to_vec()
                },
                path(opening.directory.as_ref()),
                digits(opening.near),
                opening.input.clone(),
            ],
            Request::Split(splitting) => vec![
                b"split".to_vec(),
                digits(Some(splitting.id)),
                digits(Some(u8::from(splitting.below))),
                digits(Some(u8::from(splitting.background))),
                path(splitting.directory.as_ref()),
                splitting.input.clone(),
            ],
            Request::Run(running) => vec![
                b"run".to_vec(),
                digits(Some(running.id)),
                millis(running.timeout),
                running.command.clone(),
            ],
            Request::Wait { id, timeout, until } => {
                let mut fields = vec![b"wait".to_vec(), digits(Some(id)), millis(*timeout)];
                if *until != Until::default() {
                    fields.extend([
                        until
                            .text
                            .as_ref()
                            .map_or_default(|text| text.as_bytes().to_vec()),
                        millis(until.idle),
                        digits(until.password.then_some(1)),
                    ]);
                }
                fields
            }
            Request::Focus { id } => vec![b"focus".to_vec(), digits(Some(id))],
            Request::Close { id } => vec![b"close".to_vec(), digits(Some(id))],
            Request::Title { id, text } => vec![
                b"title".to_vec(),
                digits(Some(id)),
                text.as_bytes().to_vec(),
            ],
            Request::Connect(connecting) => vec![
                b"connect".to_vec(),
                connecting.host.as_bytes().to_vec(),
                digits(connecting.port),
                digits(connecting.near),
            ],
        };
        fields.join(&0)
    }

    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Request> {
        let fields: Vec<&[u8]> = bytes.split(|byte| *byte == 0).collect();
        Some(match fields.as_slice() {
            [b"list"] => Request::List,
            [b"stats"] => Request::Stats,
            [b"read", id, lines] => Request::Read {
                id: number(id)?,
                lines: optional(lines).ok()?,
            },
            [b"output", id] => Request::Output { id: number(id)? },
            [b"command", id, command] => Request::Command {
                id: number(id)?,
                number: number(command)?,
            },
            [b"screen", id] => Request::Screen { id: number(id)? },
            [b"visible", id] => Request::Visible { id: number(id)? },
            [b"selection", id] => Request::Selection {
                id: optional(id).ok()?,
            },
            [b"position", id, lines] => Request::Position {
                id: number(id)?,
                lines: optional(lines).ok()?,
            },
            [b"since", id, position] => Request::Since {
                id: number(id)?,
                position: number(position)?,
            },
            [b"history", id] => Request::History { id: number(id)? },
            [b"screenshot", id] => Request::Screenshot { id: number(id)? },
            [b"send", id, text] => Request::Send {
                id: number(id)?,
                text: text.to_vec(),
            },
            [b"keys", id, keys @ ..] if !keys.is_empty() => Request::Keys {
                id: number(id)?,
                keys: keys.iter().map(|key| number(key)).collect::<Option<_>>()?,
            },
            [b"paste", id, enter @ (b"0" | b"1"), text] => Request::Paste {
                id: number(id)?,
                text: str::from_utf8(text).ok()?.to_owned(),
                enter: *enter == b"1",
            },
            [verb @ (b"open" | BACKGROUND), path, near, input] => Request::Open(Opening {
                directory: directory(path),
                near: optional(near).ok()?,
                background: *verb == BACKGROUND,
                input: input.to_vec(),
            }),
            [
                b"split",
                id,
                below @ (b"0" | b"1"),
                background @ (b"0" | b"1"),
                path,
                input,
            ] => Request::Split(Splitting {
                id: number(id)?,
                below: *below == b"1",
                background: *background == b"1",
                directory: directory(path),
                input: input.to_vec(),
            }),
            [b"run", id, timeout, command] => Request::Run(Running {
                id: number(id)?,
                command: command.to_vec(),
                timeout: duration(timeout).ok()?,
            }),
            [b"wait", id, timeout] => Request::Wait {
                id: number(id)?,
                timeout: duration(timeout).ok()?,
                until: Until::default(),
            },
            [b"wait", id, timeout, text, idle, password @ (b"" | b"1")] => Request::Wait {
                id: number(id)?,
                timeout: duration(timeout).ok()?,
                until: Until {
                    text: Some(str::from_utf8(text).ok()?.to_owned())
                        .filter(|text| !text.is_empty()),
                    idle: duration(idle).ok()?,
                    password: !password.is_empty(),
                },
            },
            [b"focus", id] => Request::Focus { id: number(id)? },
            [b"close", id] => Request::Close { id: number(id)? },
            [b"title", id, text] => Request::Title {
                id: number(id)?,
                text: str::from_utf8(text).ok()?.to_owned(),
            },
            [b"connect", host, port, near] if !host.is_empty() => Request::Connect(Connecting {
                host: str::from_utf8(host).ok()?.to_owned(),
                port: optional(port).ok()?,
                near: optional(near).ok()?,
            }),
            _ => return None,
        })
    }
}

impl Report {
    fn encode(&self) -> Vec<u8> {
        let outcome = match self.outcome {
            Outcome::Ended(status) => digits(status),
            Outcome::Running => b"running".to_vec(),
        };
        let head = [
            b"report".to_vec(),
            outcome,
            digits(Some(milliseconds(self.elapsed))),
            digits(Some(u8::from(self.cut))),
        ]
        .join(&b' ');
        [head.as_slice(), b"\n", &self.output].concat()
    }

    fn decode(head: &[u8], output: &[u8]) -> Option<Report> {
        let fields: Vec<&[u8]> = head.split(|byte| *byte == b' ').collect();
        let [outcome, elapsed, cut] = fields.as_slice() else {
            return None;
        };
        Some(Report {
            outcome: match *outcome {
                b"running" => Outcome::Running,
                status => Outcome::Ended(optional(status).ok()?),
            },
            elapsed: Duration::from_millis(number(elapsed)?),
            cut: match *cut {
                b"0" => false,
                b"1" => true,
                _ => return None,
            },
            output: output.to_vec(),
        })
    }
}

impl Reply {
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Reply::Success(payload) => [b"ok\n".as_slice(), payload].concat(),
            Reply::Lost(payload) => [b"lost\n".as_slice(), payload].concat(),
            Reply::Ended(payload) => [b"ended\n".as_slice(), payload].concat(),
            Reply::Timeout(payload) => [b"timeout\n".as_slice(), payload].concat(),
            Reply::Report(report) => report.encode(),
            Reply::Failure(message) => format!("error {}\n", field(message)).into_bytes(),
        }
    }

    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Reply> {
        let end = bytes.iter().position(|byte| *byte == b'\n')?;
        let (head, payload) = (&bytes[..end], &bytes[end + 1..]);
        Some(match head {
            b"ok" => Reply::Success(payload.to_vec()),
            b"lost" => Reply::Lost(payload.to_vec()),
            b"ended" => Reply::Ended(payload.to_vec()),
            b"timeout" => Reply::Timeout(payload.to_vec()),
            _ => match head.strip_prefix(b"report ") {
                Some(fields) => Reply::Report(Report::decode(fields, payload)?),
                None => Reply::Failure(
                    String::from_utf8_lossy(head.strip_prefix(b"error ")?).into_owned(),
                ),
            },
        })
    }
}
