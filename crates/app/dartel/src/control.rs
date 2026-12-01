use std::ffi::OsStr;
use std::fs::{self, DirBuilder, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use winit::event_loop::EventLoopProxy;

use crate::session::{Handle, Signal};

const REQUEST_LIMIT: u64 = 1 << 24;
const STREAM_TIMEOUT: Duration = Duration::from_secs(10);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);
const RETRY: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub directory: Option<PathBuf>,
    pub near: Option<u64>,
    pub input: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    List,
    Read { id: u64, lines: Option<usize> },
    Output { id: u64 },
    Send { id: u64, text: Vec<u8> },
    Open(Opening),
    Wait { id: u64, timeout: Option<Duration> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Success(Vec<u8>),
    Timeout(Vec<u8>),
    Failure(String),
}

pub struct Entry {
    pub window: usize,
    pub tab: usize,
    pub active: bool,
    pub handle: Handle,
}

pub struct Tabs {
    pub entries: Vec<Entry>,
    pub next: u64,
}

pub enum Call {
    Tabs(Sender<Tabs>),
    Open(Opening, Sender<Result<u64, String>>),
}

pub struct Control {
    path: PathBuf,
    stopped: Arc<AtomicBool>,
}

#[derive(Clone)]
struct Link {
    calls: Sender<Call>,
    proxy: EventLoopProxy<Signal>,
    stopped: Arc<AtomicBool>,
}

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

fn field(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn record(
    id: u64,
    window: usize,
    tab: usize,
    active: bool,
    running: bool,
    directory: &str,
    title: &str,
) -> String {
    format!(
        "{id}\t{window}\t{tab}\t{}\t{}\t{}\t{}\n",
        u8::from(active),
        u8::from(running),
        field(directory),
        field(title)
    )
}

fn lined(text: &str) -> Vec<u8> {
    if text.is_empty() {
        Vec::new()
    } else {
        format!("{text}\n").into_bytes()
    }
}

fn closing() -> String {
    "dartel is closing".to_owned()
}

impl Request {
    pub fn encode(&self) -> Vec<u8> {
        let fields = match self {
            Request::List => vec![b"list".to_vec()],
            Request::Read { id, lines } => {
                vec![b"read".to_vec(), digits(Some(id)), digits(lines.as_ref())]
            }
            Request::Output { id } => vec![b"output".to_vec(), digits(Some(id))],
            Request::Send { id, text } => vec![b"send".to_vec(), digits(Some(id)), text.clone()],
            Request::Open(opening) => vec![
                b"open".to_vec(),
                opening
                    .directory
                    .as_ref()
                    .map_or_default(|directory| directory.as_os_str().as_bytes().to_vec()),
                digits(opening.near),
                opening.input.clone(),
            ],
            Request::Wait { id, timeout } => vec![
                b"wait".to_vec(),
                digits(Some(id)),
                digits(
                    timeout.map(|timeout| u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX)),
                ),
            ],
        };
        fields.join(&0)
    }

    pub fn decode(bytes: &[u8]) -> Option<Request> {
        let fields: Vec<&[u8]> = bytes.split(|byte| *byte == 0).collect();
        Some(match fields.as_slice() {
            [b"list"] => Request::List,
            [b"read", id, lines] => Request::Read {
                id: number(id)?,
                lines: optional(lines).ok()?,
            },
            [b"output", id] => Request::Output { id: number(id)? },
            [b"send", id, text] => Request::Send {
                id: number(id)?,
                text: text.to_vec(),
            },
            [b"open", directory, near, input] => Request::Open(Opening {
                directory: (!directory.is_empty())
                    .then(|| PathBuf::from(OsStr::from_bytes(directory))),
                near: optional(near).ok()?,
                input: input.to_vec(),
            }),
            [b"wait", id, timeout] => Request::Wait {
                id: number(id)?,
                timeout: optional(timeout).ok()?.map(Duration::from_millis),
            },
            _ => return None,
        })
    }
}

impl Reply {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Reply::Success(payload) => [b"ok\n".as_slice(), payload].concat(),
            Reply::Timeout(payload) => [b"timeout\n".as_slice(), payload].concat(),
            Reply::Failure(message) => format!("error {}\n", field(message)).into_bytes(),
        }
    }

    pub fn decode(bytes: &[u8]) -> Option<Reply> {
        let end = bytes.iter().position(|byte| *byte == b'\n')?;
        let (head, payload) = (&bytes[..end], &bytes[end + 1..]);
        Some(match head {
            b"ok" => Reply::Success(payload.to_vec()),
            b"timeout" => Reply::Timeout(payload.to_vec()),
            _ => {
                Reply::Failure(String::from_utf8_lossy(head.strip_prefix(b"error ")?).into_owned())
            }
        })
    }
}

impl Link {
    fn ask<T>(&self, call: impl FnOnce(Sender<T>) -> Call) -> Result<T, String> {
        let (reply, answer) = mpsc::channel();
        self.calls.send(call(reply)).map_err(|_| closing())?;
        self.proxy
            .send_event(Signal::Control)
            .map_err(|_| closing())?;
        answer
            .recv_timeout(ANSWER_TIMEOUT)
            .map_err(|_| "the window did not answer".to_owned())
    }

    fn tab(&self, id: u64) -> Result<Handle, String> {
        let tabs = self.ask(Call::Tabs)?;
        tabs.entries
            .into_iter()
            .map(|entry| entry.handle)
            .find(|handle| handle.id() == id && !handle.ended())
            .ok_or_else(|| {
                if id < tabs.next {
                    format!("tab {id} is closed")
                } else {
                    format!("no tab has the id {id}")
                }
            })
    }

    fn list(&self) -> Result<Reply, String> {
        let listing: String = self
            .ask(Call::Tabs)?
            .entries
            .iter()
            .map(|entry| {
                let term = entry.handle.term();
                record(
                    entry.handle.id(),
                    entry.window,
                    entry.tab,
                    entry.active,
                    term.running(),
                    term.directory().map_or("", |(_, path)| path),
                    term.title(),
                )
            })
            .collect();
        Ok(Reply::Success(listing.into_bytes()))
    }

    fn wait(&self, handle: &Handle, timeout: Option<Duration>) -> Result<Reply, String> {
        let deadline = timeout.and_then(|timeout| Instant::now().checked_add(timeout));
        loop {
            let (running, status, finished) = {
                let term = handle.term();
                (term.running(), term.last_status(), term.finished())
            };
            if !running && handle.settled(finished) {
                return Ok(Reply::Success(lined(
                    &status.map_or_default(|code| code.to_string()),
                )));
            }
            if handle.ended() {
                return Err(format!("tab {} is closed", handle.id()));
            }
            if self.stopped.load(Ordering::Acquire) {
                return Err("the control socket was closed".to_owned());
            }
            let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                return Ok(Reply::Timeout(Vec::new()));
            }
            thread::sleep(left.map_or(POLL, |left| left.min(POLL)));
        }
    }

    fn serve(&self, request: Request) -> Result<Reply, String> {
        match request {
            Request::List => self.list(),
            Request::Read { id, lines } => {
                let handle = self.tab(id)?;
                let text = {
                    let term = handle.term();
                    term.tail(lines.unwrap_or_else(|| term.lines()))
                        .map(|span| term.text(span))
                };
                Ok(Reply::Success(lined(&text.unwrap_or_default())))
            }
            Request::Output { id } => {
                let handle = self.tab(id)?;
                let text = {
                    let term = handle.term();
                    term.last_output().map(|span| term.text(span))
                };
                text.map(|text| Reply::Success(lined(text.trim_end())))
                    .ok_or_else(|| format!("tab {id} has no command output"))
            }
            Request::Send { id, text } => {
                if self.tab(id)?.send(text) {
                    Ok(Reply::Success(Vec::new()))
                } else {
                    Err(format!("tab {id} is closed"))
                }
            }
            Request::Open(opening) => {
                let id = self.ask(|reply| Call::Open(opening, reply))??;
                Ok(Reply::Success(format!("{id}\n").into_bytes()))
            }
            Request::Wait { id, timeout } => self.wait(&self.tab(id)?, timeout),
        }
    }

    fn converse(&self, mut stream: UnixStream) -> io::Result<()> {
        stream.set_read_timeout(Some(STREAM_TIMEOUT))?;
        stream.set_write_timeout(Some(STREAM_TIMEOUT))?;
        let mut bytes = Vec::new();
        Read::by_ref(&mut stream)
            .take(REQUEST_LIMIT + 1)
            .read_to_end(&mut bytes)?;
        let reply = if bytes.len() as u64 > REQUEST_LIMIT {
            Reply::Failure("the request is too long".to_owned())
        } else {
            Request::decode(&bytes).map_or_else(
                || Reply::Failure("malformed request".to_owned()),
                |request| self.serve(request).unwrap_or_else(Reply::Failure),
            )
        };
        stream.write_all(&reply.encode())?;
        stream.shutdown(Shutdown::Both)
    }

    fn listen(&self, listener: &UnixListener) {
        for stream in listener.incoming() {
            if self.stopped.load(Ordering::Acquire) {
                break;
            }
            match stream {
                Ok(stream) => {
                    let link = self.clone();
                    let _ = thread::Builder::new()
                        .name("dartel-request".into())
                        .spawn(move || link.converse(stream));
                }
                Err(_) => thread::sleep(RETRY),
            }
        }
    }
}

impl Control {
    pub fn start(
        directory: &Path,
        calls: Sender<Call>,
        proxy: EventLoopProxy<Signal>,
    ) -> io::Result<Control> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        let path = directory.join(format!("control-{}.sock", process::id()));
        if let Err(error) = fs::remove_file(&path)
            && error.kind() != ErrorKind::NotFound
        {
            return Err(error);
        }
        let listener = UnixListener::bind(&path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        let control = Control {
            path,
            stopped: Arc::new(AtomicBool::new(false)),
        };
        fs::set_permissions(&control.path, Permissions::from_mode(0o600))?;
        let link = Link {
            calls,
            proxy,
            stopped: Arc::clone(&control.stopped),
        };
        thread::Builder::new()
            .name("dartel-control".into())
            .spawn(move || link.listen(&listener))?;
        Ok(control)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Control {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = UnixStream::connect(&self.path);
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opening(directory: Option<&str>, near: Option<u64>, input: &[u8]) -> Request {
        Request::Open(Opening {
            directory: directory.map(PathBuf::from),
            near,
            input: input.to_vec(),
        })
    }

    #[test]
    fn every_request_decodes_to_itself() {
        for request in [
            Request::List,
            Request::Read { id: 3, lines: None },
            Request::Read {
                id: 3,
                lines: Some(40),
            },
            Request::Output { id: 7 },
            Request::Send {
                id: 1,
                text: b"ls -l\r".to_vec(),
            },
            opening(None, None, b""),
            opening(Some("/tmp/a b"), Some(2), b"echo hello\r"),
            Request::Wait {
                id: 4,
                timeout: None,
            },
            Request::Wait {
                id: 4,
                timeout: Some(Duration::from_millis(1500)),
            },
        ] {
            assert_eq!(Request::decode(&request.encode()), Some(request));
        }
    }

    #[test]
    fn request_fields_are_separated_by_nul_bytes() {
        assert_eq!(
            Request::Send {
                id: 12,
                text: b"a b".to_vec()
            }
            .encode(),
            b"send\x0012\x00a b"
        );
    }

    #[test]
    fn sent_text_keeps_newlines_spaces_and_control_characters() {
        let text = "line one\nline two\r\t\x03 \u{3042}\x1b[A"
            .as_bytes()
            .to_vec();
        assert_eq!(
            Request::decode(
                &Request::Send {
                    id: 1,
                    text: text.clone()
                }
                .encode()
            ),
            Some(Request::Send { id: 1, text })
        );
    }

    #[test]
    fn opening_keeps_a_directory_that_is_not_utf8() {
        let directory = PathBuf::from(OsStr::from_bytes(b"/tmp/\xFF"));
        let request = Request::Open(Opening {
            directory: Some(directory),
            near: None,
            input: Vec::new(),
        });
        assert_eq!(Request::decode(&request.encode()), Some(request));
    }

    #[test]
    fn longest_timeout_is_kept_as_the_most_milliseconds() {
        assert_eq!(
            Request::decode(
                &Request::Wait {
                    id: 1,
                    timeout: Some(Duration::MAX)
                }
                .encode()
            ),
            Some(Request::Wait {
                id: 1,
                timeout: Some(Duration::from_millis(u64::MAX))
            })
        );
    }

    #[test]
    fn unknown_request_is_malformed() {
        assert_eq!(Request::decode(b"quit"), None);
        assert_eq!(Request::decode(b""), None);
    }

    #[test]
    fn request_with_a_wrong_field_count_is_malformed() {
        for bytes in [
            b"list\x00".as_slice(),
            b"read\x003",
            b"output\x003\x00",
            b"send\x001",
            b"open\x00\x00",
            b"wait\x001\x00\x00",
        ] {
            assert_eq!(Request::decode(bytes), None);
        }
    }

    #[test]
    fn request_with_a_field_that_is_not_a_number_is_malformed() {
        for bytes in [
            b"read\x00x\x00".as_slice(),
            b"read\x001\x00-2",
            b"output\x00",
            b"send\x00\xFF\x00a",
            b"open\x00\x00one\x00",
            b"wait\x001\x001.5",
        ] {
            assert_eq!(Request::decode(bytes), None);
        }
    }

    #[test]
    fn every_reply_decodes_to_itself() {
        for reply in [
            Reply::Success(Vec::new()),
            Reply::Success(b"one\ntwo\n\x00three".to_vec()),
            Reply::Timeout(Vec::new()),
            Reply::Failure("no tab has the id 9".to_owned()),
        ] {
            assert_eq!(Reply::decode(&reply.encode()), Some(reply));
        }
    }

    #[test]
    fn reply_starts_with_its_status_line() {
        assert_eq!(Reply::Success(b"3\n".to_vec()).encode(), b"ok\n3\n");
        assert_eq!(Reply::Timeout(Vec::new()).encode(), b"timeout\n");
        assert_eq!(
            Reply::Failure("tab 2 is closed".to_owned()).encode(),
            b"error tab 2 is closed\n"
        );
    }

    #[test]
    fn failure_message_stays_on_one_line() {
        assert_eq!(
            Reply::Failure("one\ntwo".to_owned()).encode(),
            b"error one two\n"
        );
    }

    #[test]
    fn reply_without_a_status_line_is_malformed() {
        for bytes in [b"".as_slice(), b"ok", b"done\n", b"error\n", b"OK\npayload"] {
            assert_eq!(Reply::decode(bytes), None);
        }
    }

    #[test]
    fn record_separates_the_fields_with_tabs() {
        assert_eq!(
            record(5, 1, 2, true, false, "/home/u", "vim notes.txt"),
            "5\t1\t2\t1\t0\t/home/u\tvim notes.txt\n"
        );
    }

    #[test]
    fn record_leaves_an_unknown_directory_empty() {
        assert_eq!(record(0, 2, 1, false, true, "", ""), "0\t2\t1\t0\t1\t\t\n");
    }

    #[test]
    fn record_replaces_control_characters_with_spaces() {
        assert_eq!(
            record(1, 1, 1, false, false, "/tmp/a\tb", "x\ny\u{1b}z"),
            "1\t1\t1\t0\t0\t/tmp/a b\tx y z\n"
        );
    }

    #[test]
    fn lined_text_ends_with_a_newline_unless_it_is_empty() {
        assert_eq!(lined("a\nb"), b"a\nb\n");
        assert_eq!(lined(""), b"");
    }
}
