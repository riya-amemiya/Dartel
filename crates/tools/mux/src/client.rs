use std::io::{self, ErrorKind, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use dartel_pty::Size;
use dartel_tty::{Raw, Tty};

use crate::wire::{self, Ending, Message};

const TICK: Duration = Duration::from_millis(100);
const READ: usize = 1 << 12;
const ENTER: &str = "\x1b[?1049h\x1b[?7l\x1b[>0u";
const LEAVE: &str = concat!(
    "\x1b[?2026l\x1b[0m\x1b[?7h\x1b[<u\x1b[?1l\x1b>",
    "\x1b[?2004l\x1b[?1004l\x1b[?1003l\x1b[?1002l\x1b[?1006l",
    "\x1b[0 q\x1b[?25h\x1b[?1049l",
);

fn resize(size: Size) -> Message {
    Message::Resize {
        cols: size.cols,
        rows: size.lines,
    }
}

fn keys(stream: &UnixStream, tty: &Tty, raw: &Raw<'_>, done: &AtomicBool) {
    let mut buffer = [0; READ];
    let mut size = Size::of(tty).ok();
    while !done.load(Ordering::Acquire) {
        let count = match raw.read_timeout(&mut buffer, Some(TICK)) {
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => 0,
            Err(_) => break,
        };
        let now = Size::of(tty).ok();
        let messages = [
            (count > 0).then(|| Message::Input(buffer[..count].to_vec())),
            now.filter(|_| now != size).map(resize),
        ];
        size = now;
        if messages
            .iter()
            .flatten()
            .any(|message| wire::write(stream, message).is_err())
        {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

fn show(stream: &UnixStream, mut screen: &Raw<'_>, first: Message) -> io::Result<(Ending, String)> {
    let mut message = first;
    loop {
        match message {
            Message::Output(bytes) => screen.write_all(&bytes)?,
            Message::End { ending, text } => return Ok((ending, text)),
            _ => {}
        }
        message = wire::read(stream)?;
    }
}

pub(crate) fn attach(
    stream: &UnixStream,
    tty: &Tty,
    hello: &Message,
) -> io::Result<(Ending, String)> {
    wire::write(stream, hello)?;
    let first = wire::read(stream)?;
    if let Message::End { ending, text } = first {
        return Ok((ending, text));
    }
    let raw = tty.raw()?;
    (&raw).write_all(ENTER.as_bytes())?;
    let done = AtomicBool::new(false);
    let outcome = thread::scope(|scope| {
        scope.spawn(|| keys(stream, tty, &raw, &done));
        let outcome = show(stream, &raw, first);
        done.store(true, Ordering::Release);
        outcome
    });
    let _ = (&raw).write_all(LEAVE.as_bytes());
    outcome
}
