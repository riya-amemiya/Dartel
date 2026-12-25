use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::ops::Range;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use dartel_config::{Named, Shortcut};
use dartel_control::wire::field;
use dartel_term::{Modes, Point, Span, Term};

use super::gate::Admitted;
use super::history::entry;
use super::{Call, Entry, Link, Picked, Reply, Request, Snapshot};
use crate::app::SYNC_TIMEOUT;
use crate::input;
use crate::output::Output;
use crate::session::{Ending, Handle};

const REQUEST_LIMIT: u64 = 1 << 24;
const STREAM_TIMEOUT: Duration = Duration::from_secs(10);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_millis(100);
const UPDATE_POLL: Duration = Duration::from_millis(5);

enum Answer {
    Whole(Reply),
    Output(Output),
    Stats(Link),
}

struct Record<'a> {
    id: u64,
    window: usize,
    tab: usize,
    active: bool,
    running: bool,
    directory: &'a str,
    title: &'a str,
    used: bool,
    shown: Range<usize>,
    rows: usize,
    picked: Option<Duration>,
}

impl Record<'_> {
    fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}-{}/{}\t{}\n",
            self.id,
            self.window,
            self.tab,
            u8::from(self.active),
            u8::from(self.running),
            field(self.directory),
            field(self.title),
            u8::from(self.used),
            self.shown.start + 1,
            self.shown.end,
            self.rows,
            self.picked
                .map_or_default(|since| since.as_secs().to_string())
        )
    }
}

fn shown(term: &Term) -> Range<usize> {
    let first = term.grid().history() - term.display_offset();
    first..first + term.visible_lines()
}

fn visible(term: &Term) -> String {
    let rows = shown(term);
    let text = term.text(Span {
        start: Point {
            line: rows.start,
            column: 0,
        },
        end: Point {
            line: rows.end - 1,
            column: term.cols() - 1,
        },
    });
    text.trim_end_matches('\n').to_owned()
}

impl Picked {
    fn age(&self) -> Duration {
        match self {
            Picked::Kept(_, at) => at.elapsed(),
            Picked::Marked(_) => Duration::ZERO,
        }
    }

    fn text(&self, term: &Term) -> String {
        match self {
            Picked::Kept(text, _) => text.to_string(),
            Picked::Marked(selection) => term.selected(*selection),
        }
    }
}

pub(super) fn lined(text: &str) -> Vec<u8> {
    if text.is_empty() {
        Vec::new()
    } else {
        format!("{text}\n").into_bytes()
    }
}

fn tail(term: &Term, lines: Option<usize>) -> String {
    term.tail(lines.unwrap_or_else(|| term.lines()))
        .map_or_default(|span| term.text(span))
}

fn placed(position: u32, text: &str) -> Vec<u8> {
    [format!("{position}\n").into_bytes(), lined(text)].concat()
}

fn absent(id: u64, next: u64) -> String {
    if id < next {
        format!("tab {id} is closed")
    } else {
        format!("no tab has the id {id}")
    }
}

pub(super) fn refusal(id: u64, held: Option<Ending>) -> String {
    match held {
        Some(Ending::Exited(_)) => format!("the process in tab {id} has exited"),
        Some(Ending::Panicked) => format!("the thread that reads the output of tab {id} panicked"),
        None => format!("tab {id} is closed"),
    }
}

fn closing() -> String {
    "dartel is closing".to_owned()
}

fn missing(id: u64, number: u64, known: bool) -> String {
    if known {
        format!("the output of command {number} is no longer in tab {id}")
    } else {
        format!("tab {id} has no command {number}")
    }
}

impl Answer {
    fn write(self, out: &mut impl Write) -> io::Result<()> {
        match self {
            Answer::Whole(reply) => out.write_all(&reply.encode()),
            Answer::Output(output) => {
                out.write_all(&Reply::Success(Vec::new()).encode())?;
                output.write(out)
            }
            Answer::Stats(link) => {
                out.write_all(&Reply::Success(Vec::new()).encode())?;
                link.stats(out)
            }
        }
    }
}

fn pressed(id: u64, keys: &[Shortcut], modes: Modes, keyboard: u8) -> Result<Vec<u8>, String> {
    keys.iter()
        .map(|&key| {
            input::press(key, modes, keyboard).ok_or_else(|| {
                format!(
                    "`{key}` needs the kitty keyboard protocol, which the program in tab {id} has not turned on"
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|keys| keys.concat())
}

fn state(handle: &Handle) -> (Modes, u8) {
    let term = handle.term();
    (term.modes(), term.keyboard())
}

impl Link {
    pub(super) fn ask<T>(&self, call: impl FnOnce(Sender<T>) -> Call) -> Result<T, String> {
        let (reply, answer) = mpsc::channel();
        self.calls.send(call(reply)).map_err(|_| closing())?;
        if !self.waker.control() {
            return Err(closing());
        }
        answer
            .recv_timeout(ANSWER_TIMEOUT)
            .map_err(|_| "the window did not answer".to_owned())
    }

    fn entry(&self, id: u64) -> Result<Entry, String> {
        self.ask(Call::Tabs)?
            .entry(id)
            .map_err(|next| absent(id, next))
    }

    pub(super) fn deliver(&self, handle: &Handle, bytes: Vec<u8>) -> Result<Reply, String> {
        let marked = handle.typed();
        if handle.send(bytes) {
            if !marked {
                self.waker.wake(handle.id());
            }
            Ok(Reply::Success(Vec::new()))
        } else {
            Err(refusal(handle.id(), handle.held()))
        }
    }

    pub(super) fn tab(&self, id: u64) -> Result<Handle, String> {
        self.entry(id).map(|entry| entry.handle)
    }

    fn selection(&self, id: Option<u64>) -> Result<Reply, String> {
        let (handle, picked) = if let Some(id) = id {
            let entry = self.entry(id)?;
            entry
                .picked
                .map(|picked| (entry.handle, picked))
                .ok_or_else(|| format!("tab {id} has no selected text"))?
        } else {
            self.gate
                .entries(self.ask(Call::Tabs)?)
                .into_iter()
                .filter(|entry| !entry.handle.closing())
                .filter_map(|entry| Some((entry.handle, entry.picked?)))
                .min_by_key(|(_, picked)| picked.age())
                .ok_or("no tab has selected text")?
        };
        let text = picked.text(&handle.term());
        Ok(Reply::Success(lined(&text)))
    }

    fn change(
        &self,
        id: u64,
        call: impl FnOnce(Sender<Result<(), u64>>) -> Call,
    ) -> Result<Reply, String> {
        self.ask(call)?.map_err(|next| absent(id, next))?;
        Ok(Reply::Success(Vec::new()))
    }

    fn screenshot(&self, id: u64) -> Result<Reply, String> {
        let start = Instant::now();
        loop {
            let late = start.elapsed() >= SYNC_TIMEOUT;
            match self
                .ask(|reply| Call::Screenshot(id, late, reply))?
                .map_err(|next| absent(id, next))?
            {
                Snapshot::Drawn(shot) => {
                    return shot
                        .read()
                        .map(|image| Reply::Success(dartel_png::encode(&image)))
                        .ok_or_else(|| {
                            format!("the picture of tab {id} could not be read from the GPU")
                        });
                }
                Snapshot::Updating => thread::sleep(UPDATE_POLL),
                Snapshot::TooLarge => {
                    return Err(format!(
                        "the picture of tab {id} is larger than the GPU can draw"
                    ));
                }
            }
        }
    }

    fn list(&self) -> Result<Reply, String> {
        let listing: String = self
            .gate
            .entries(self.ask(Call::Tabs)?)
            .iter()
            .map(|entry| {
                let mut term = entry.handle.term();
                term.rewrap();
                Record {
                    id: entry.handle.id(),
                    window: entry.window,
                    tab: entry.tab,
                    active: entry.active,
                    running: entry.handle.running(&term),
                    directory: term.directory().map_or("", |(_, path)| path),
                    title: entry.title.as_deref().unwrap_or(term.title()),
                    used: entry.used,
                    shown: shown(&term),
                    rows: term.grid().total(),
                    picked: entry.picked.as_ref().map(Picked::age),
                }
                .line()
            })
            .collect();
        Ok(Reply::Success(listing.into_bytes()))
    }

    fn output(&self, id: u64) -> Result<Answer, String> {
        let output = self
            .tab(id)?
            .output()
            .ok_or_else(|| format!("tab {id} has no command output"))?;
        output
            .wait()
            .map_err(|error| format!("the output in tab {id} could not be stored: {error}"))?;
        Ok(Answer::Output(output))
    }

    fn serve(&self, admitted: Admitted) -> Result<Answer, String> {
        let reply = match admitted.request() {
            Request::List => self.list(),
            Request::Stats => return Ok(Answer::Stats(self.clone())),
            Request::Read { id, lines } => {
                let handle = self.tab(id)?;
                let text = {
                    let mut term = handle.term();
                    term.rewrap();
                    tail(&term, lines)
                };
                Ok(Reply::Success(lined(&text)))
            }
            Request::Position { id, lines } => {
                let handle = self.tab(id)?;
                let (text, position) = {
                    let mut term = handle.term();
                    term.rewrap();
                    (tail(&term, lines), term.position())
                };
                Ok(Reply::Success(placed(position, &text)))
            }
            Request::Since { id, position } => {
                let handle = self.tab(id)?;
                let (fresh, next) = {
                    let mut term = handle.term();
                    term.rewrap();
                    (term.since(position), term.position())
                };
                let fresh =
                    fresh.ok_or_else(|| format!("{position} is not a position of tab {id}"))?;
                let payload = placed(next, &fresh.text);
                Ok(if fresh.lost {
                    Reply::Lost(payload)
                } else {
                    Reply::Success(payload)
                })
            }
            Request::Output { id } => return self.output(id),
            Request::Command { id, number } => {
                let handle = self.tab(id)?;
                let mut term = handle.term();
                term.rewrap();
                term.command_output(number)
                    .map(|text| Reply::Success(lined(text.trim_end())))
                    .ok_or_else(|| {
                        let known = term.commands().any(|command| command.number() == number);
                        missing(id, number, known)
                    })
            }
            Request::History { id } => {
                let handle = self.tab(id)?;
                let listing: String = handle.term().commands().map(entry).collect();
                Ok(Reply::Success(listing.into_bytes()))
            }
            Request::Screen { id } => {
                let handle = self.tab(id)?;
                let screen = handle.term().screen_json();
                Ok(Reply::Success(lined(&screen)))
            }
            Request::Visible { id } => {
                let handle = self.tab(id)?;
                let text = visible(&handle.term());
                Ok(Reply::Success(lined(&text)))
            }
            Request::Selection { id } => self.selection(id),
            Request::Screenshot { id } => self.screenshot(id),
            Request::Send { id, text } => self.deliver(&self.tab(id)?, text),
            Request::Keys { id, keys } => {
                let handle = self.tab(id)?;
                let (modes, keyboard) = state(&handle);
                self.deliver(&handle, pressed(id, &keys, modes, keyboard)?)
            }
            Request::Paste { id, text, enter } => {
                let handle = self.tab(id)?;
                let (modes, keyboard) = state(&handle);
                let end = enter
                    .then(|| input::press(Named::Enter.into(), modes, keyboard))
                    .flatten()
                    .unwrap_or_default();
                self.deliver(&handle, [input::pasted(&text, modes), end].concat())
            }
            Request::Open(opening) => {
                let id = self.ask(|reply| Call::Open(opening, reply))??;
                Ok(Reply::Success(format!("{id}\n").into_bytes()))
            }
            Request::Split(splitting) => {
                let id = splitting.id;
                let new = self
                    .ask(|reply| Call::Split(splitting, reply))?
                    .map_err(|next| absent(id, next))??;
                Ok(Reply::Success(format!("{new}\n").into_bytes()))
            }
            Request::Connect(connecting) => {
                let id = self.ask(|reply| Call::Connect(connecting, reply))??;
                Ok(Reply::Success(format!("{id}\n").into_bytes()))
            }
            Request::Run(running) => self.run(&running),
            Request::Wait { id, timeout, until } => self.wait(&self.tab(id)?, timeout, &until),
            Request::Focus { id } => self.change(id, |reply| Call::Focus(id, reply)),
            Request::Close { id } => self.change(id, |reply| Call::Close(id, reply)),
            Request::Title { id, text } => self.change(id, |reply| Call::Title(id, text, reply)),
        };
        reply.map(Answer::Whole)
    }

    fn converse(&self, mut stream: UnixStream) -> io::Result<()> {
        stream.set_read_timeout(Some(STREAM_TIMEOUT))?;
        stream.set_write_timeout(Some(STREAM_TIMEOUT))?;
        let mut bytes = Vec::new();
        Read::by_ref(&mut stream)
            .take(REQUEST_LIMIT + 1)
            .read_to_end(&mut bytes)?;
        let answer = if bytes.len() as u64 > REQUEST_LIMIT {
            Err("the request is too long".to_owned())
        } else {
            Request::decode(&bytes)
                .ok_or_else(|| "malformed request".to_owned())
                .and_then(|request| self.gate.admit(request, |id| Ok(self.tab(id)?.opened())))
                .and_then(|admitted| self.serve(admitted))
        };
        answer
            .unwrap_or_else(|message| Answer::Whole(Reply::Failure(message)))
            .write(&mut stream)?;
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
    use std::time::Instant;

    use dartel_pty::Exit;
    use dartel_term::Selection;
    use dartel_vt::Parser;

    use super::*;
    use crate::output::Keeper;

    fn sent(answer: Answer) -> Vec<u8> {
        let mut bytes = Vec::new();
        answer.write(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn answer_of_a_reply_is_its_encoding() {
        let reply = Reply::Failure("tab 3 is closed".to_owned());
        assert_eq!(sent(Answer::Whole(reply)), b"error tab 3 is closed\n");
    }

    #[test]
    fn answer_of_an_output_ends_after_its_last_line_with_text() {
        let mut term = Term::new(5, 10, 0);
        Parser::new().advance(&mut term, b"\x1b]133;C\x07one\r\ntwo\r\n");
        let output = Keeper::new(None).read(&mut term).unwrap();
        assert_eq!(sent(Answer::Output(output)), b"ok\none\ntwo\n");
    }

    const RECORD: Record = Record {
        id: 5,
        window: 1,
        tab: 2,
        active: true,
        running: false,
        directory: "/home/u",
        title: "vim notes.txt",
        used: true,
        shown: 100..124,
        rows: 900,
        picked: Some(Duration::from_millis(3900)),
    };

    fn fed(input: &str) -> Term {
        let mut term = Term::new(3, 5, 100);
        Parser::new().advance(&mut term, input.as_bytes());
        term
    }

    #[test]
    fn pressed_keys_are_joined_in_their_order() {
        assert_eq!(
            pressed(
                3,
                &["ctrl+u", "l", "s", "enter"].map(|name| name.parse().unwrap()),
                Modes::default(),
                0
            ),
            Ok(b"\x15ls\r".to_vec())
        );
    }

    #[test]
    fn pressed_key_without_a_sequence_is_named_with_its_tab() {
        assert_eq!(
            pressed(
                3,
                &["up", "ctrl+1"].map(|name| name.parse().unwrap()),
                Modes::default(),
                0
            ),
            Err(
                "`ctrl+1` needs the kitty keyboard protocol, which the program in tab 3 has not turned on"
                    .to_owned()
            )
        );
    }

    #[test]
    fn record_separates_the_fields_with_tabs() {
        assert_eq!(
            RECORD.line(),
            "5\t1\t2\t1\t0\t/home/u\tvim notes.txt\t1\t101-124/900\t3\n"
        );
    }

    #[test]
    fn record_leaves_an_unknown_directory_and_a_missing_selection_empty() {
        assert_eq!(
            Record {
                active: false,
                running: true,
                directory: "",
                title: "",
                used: false,
                picked: None,
                ..RECORD
            }
            .line(),
            "5\t1\t2\t0\t1\t\t\t0\t101-124/900\t\n"
        );
    }

    #[test]
    fn record_replaces_control_characters_with_spaces() {
        assert_eq!(
            Record {
                directory: "/tmp/a\tb",
                title: "x\ny\u{1b}z",
                ..RECORD
            }
            .line(),
            "5\t1\t2\t1\t0\t/tmp/a b\tx y z\t1\t101-124/900\t3\n"
        );
    }

    #[test]
    fn shown_rows_at_the_bottom_are_the_last_ones() {
        assert_eq!(shown(&fed("1\r\n2\r\n3\r\n4\r\n5")), 2..5);
    }

    #[test]
    fn shown_rows_follow_the_view_into_the_scrollback() {
        let mut term = fed("1\r\n2\r\n3\r\n4\r\n5");
        term.scroll_display(2);
        assert_eq!(shown(&term), 0..3);
    }

    #[test]
    fn shown_rows_hold_the_rows_that_the_top_and_the_bottom_cut() {
        let mut term = fed("1\r\n2\r\n3\r\n4\r\n5");
        term.scroll_pixels(1);
        assert_eq!(shown(&term), 1..5);
    }

    #[test]
    fn visible_text_is_the_text_of_the_shown_rows() {
        let mut term = fed("1\r\n2\r\n3\r\n4\r\n5");
        term.scroll_display(1);
        assert_eq!(visible(&term), "2\n3\n4");
    }

    #[test]
    fn visible_text_leaves_out_the_blank_rows_at_the_bottom() {
        assert_eq!(visible(&fed("\r\na")), "\na");
        assert_eq!(visible(&fed("a")), "a");
    }

    #[test]
    fn marked_selection_is_read_from_the_terminal() {
        let marked = Picked::Marked(Selection::Stream(Span {
            start: Point { line: 0, column: 1 },
            end: Point { line: 1, column: 0 },
        }));
        assert_eq!(marked.text(&fed("abc\r\nde")), "bc\nd");
        assert_eq!(marked.age(), Duration::ZERO);
    }

    #[test]
    fn kept_selection_stays_the_text_it_was() {
        let kept = Picked::Kept("error".into(), Instant::now());
        assert_eq!(kept.text(&fed("\x1b[2J")), "error");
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
    fn missing_output_of_a_listed_command_is_no_longer_in_the_tab() {
        assert_eq!(
            missing(3, 7, true),
            "the output of command 7 is no longer in tab 3"
        );
    }

    #[test]
    fn missing_output_of_an_unlisted_number_names_no_command() {
        assert_eq!(missing(3, 7, false), "tab 3 has no command 7");
    }

    #[test]
    fn placed_text_follows_the_line_of_its_position() {
        assert_eq!(placed(12, "a\nb"), b"12\na\nb\n");
        assert_eq!(placed(12, ""), b"12\n");
    }

    #[test]
    fn tail_without_a_line_count_reads_as_many_lines_as_the_screen_has() {
        let mut term = Term::new(2, 10, 10);
        Parser::new().advance(&mut term, b"a\r\nb\r\nc");
        assert_eq!(tail(&term, None), "b\nc");
        assert_eq!(tail(&term, Some(3)), "a\nb\nc");
    }

    #[test]
    fn lined_text_ends_with_a_newline_unless_it_is_empty() {
        assert_eq!(lined("a\nb"), b"a\nb\n");
        assert_eq!(lined(""), b"");
    }
}
