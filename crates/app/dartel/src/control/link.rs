use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use dartel_control::wire::field;
use dartel_pty::Exit;

use super::{Call, Link, Reply, Request};
use crate::session::{Ending, Handle, Signal};

const REQUEST_LIMIT: u64 = 1 << 24;
const STREAM_TIMEOUT: Duration = Duration::from_secs(10);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);
const RETRY: Duration = Duration::from_millis(100);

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

fn absent(id: u64, next: u64) -> String {
    if id < next {
        format!("tab {id} is closed")
    } else {
        format!("no tab has the id {id}")
    }
}

fn refusal(id: u64, held: Option<Ending>) -> String {
    match held {
        Some(Ending::Exited(_)) => format!("the process in tab {id} has exited"),
        Some(Ending::Panicked) => format!("the thread that reads the output of tab {id} panicked"),
        None => format!("tab {id} is closed"),
    }
}

fn closing() -> String {
    "dartel is closing".to_owned()
}

fn exit_code(exit: Exit) -> i32 {
    match exit {
        Exit::Code(code) => code,
        Exit::Signal(signal) => 128 + signal,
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
            .find(|handle| handle.id() == id && !handle.closing())
            .ok_or_else(|| absent(id, tabs.next))
    }

    fn change(
        &self,
        id: u64,
        call: impl FnOnce(Sender<Result<(), u64>>) -> Call,
    ) -> Result<Reply, String> {
        self.ask(call)?.map_err(|next| absent(id, next))?;
        Ok(Reply::Success(Vec::new()))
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
                    entry.handle.running(&term),
                    term.directory().map_or("", |(_, path)| path),
                    entry.title.as_deref().unwrap_or(term.title()),
                )
            })
            .collect();
        Ok(Reply::Success(listing.into_bytes()))
    }

    fn wait(&self, handle: &Handle, timeout: Option<Duration>) -> Result<Reply, String> {
        let deadline = timeout.and_then(|timeout| Instant::now().checked_add(timeout));
        let sent = !handle.settled(handle.term().finished());
        loop {
            if let Some(ending) = handle.held() {
                return Ok(Reply::Success(lined(&exit_code(ending.exit()).to_string())));
            }
            let (running, status, finished) = {
                let term = handle.term();
                (
                    if sent {
                        term.running()
                    } else {
                        handle.running(&term)
                    },
                    term.last_status(),
                    term.finished(),
                )
            };
            if !running && handle.settled(finished) {
                return Ok(Reply::Success(lined(
                    &status.map_or_default(|code| code.to_string()),
                )));
            }
            if handle.ended() {
                return match handle.held() {
                    Some(ending) => {
                        Ok(Reply::Success(lined(&exit_code(ending.exit()).to_string())))
                    }
                    None => Err(format!("tab {} is closed", handle.id())),
                };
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
            Request::Screen { id } => {
                let handle = self.tab(id)?;
                let screen = handle.term().screen_json();
                Ok(Reply::Success(lined(&screen)))
            }
            Request::Send { id, text } => {
                let handle = self.tab(id)?;
                if handle.send(text) {
                    Ok(Reply::Success(Vec::new()))
                } else {
                    Err(refusal(id, handle.held()))
                }
            }
            Request::Open(opening) => {
                let id = self.ask(|reply| Call::Open(opening, reply))??;
                Ok(Reply::Success(format!("{id}\n").into_bytes()))
            }
            Request::Connect(connecting) => {
                let id = self.ask(|reply| Call::Connect(connecting, reply))??;
                Ok(Reply::Success(format!("{id}\n").into_bytes()))
            }
            Request::Wait { id, timeout } => self.wait(&self.tab(id)?, timeout),
            Request::Focus { id } => self.change(id, |reply| Call::Focus(id, reply)),
            Request::Close { id } => self.change(id, |reply| Call::Close(id, reply)),
            Request::Title { id, text } => self.change(id, |reply| Call::Title(id, text, reply)),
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

    pub(super) fn listen(&self, listener: &UnixListener) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn absent_id_below_the_next_id_names_a_closed_tab() {
        assert_eq!(absent(2, 5), "tab 2 is closed");
    }

    #[test]
    fn absent_id_from_the_next_id_on_names_no_tab() {
        assert_eq!(absent(5, 5), "no tab has the id 5");
    }

    #[test]
    fn refusal_for_a_held_tab_says_that_its_process_exited() {
        assert_eq!(
            refusal(3, Some(Ending::Exited(Exit::Code(0)))),
            "the process in tab 3 has exited"
        );
    }

    #[test]
    fn refusal_for_a_tab_with_a_panicked_reader_names_the_panic() {
        assert_eq!(
            refusal(3, Some(Ending::Panicked)),
            "the thread that reads the output of tab 3 panicked"
        );
    }

    #[test]
    fn refusal_for_a_tab_that_nothing_holds_says_that_it_is_closed() {
        assert_eq!(refusal(3, None), "tab 3 is closed");
    }

    #[test]
    fn exit_code_of_a_process_that_exited_is_its_status() {
        assert_eq!(exit_code(Exit::Code(3)), 3);
    }

    #[test]
    fn exit_code_of_a_process_ended_by_a_signal_is_128_plus_the_signal() {
        assert_eq!(exit_code(Exit::Signal(9)), 137);
    }

    #[test]
    fn lined_text_ends_with_a_newline_unless_it_is_empty() {
        assert_eq!(lined("a\nb"), b"a\nb\n");
        assert_eq!(lined(""), b"");
    }
}
