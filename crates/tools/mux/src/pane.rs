use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use dartel_pty::{Program, Pty, Size, Starter};
use dartel_term::Term;
use dartel_vt::Parser;

use crate::server::Event;
use crate::wire::Take;

const READ: usize = 1 << 16;
const EDITORS: [&str; 3] = ["bash", "fish", "zsh"];
const ANSWERED: Duration = Duration::from_millis(300);
const SILENT: Duration = Duration::from_secs(1);

struct Typed {
    finished: u32,
    at: Instant,
}

pub(crate) struct Watch {
    sent: bool,
    rested: Option<Instant>,
}

pub(crate) struct Pane {
    pty: Pty,
    term: Term,
    parser: Parser,
    input: Sender<Vec<u8>>,
    program: String,
    typed: Option<Typed>,
    heard: Option<Instant>,
    marked: bool,
    edits: bool,
}

fn size(cols: u16, lines: u16) -> Size {
    Size {
        lines: lines.max(1),
        cols: cols.max(2),
        width: 0,
        height: 0,
    }
}

fn read(id: u32, mut reader: impl Read, events: &Sender<Event>) {
    let mut buffer = vec![0; READ];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => {
                if events
                    .send(Event::Output(id, buffer[..count].to_vec()))
                    .is_err()
                {
                    return;
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

impl Pane {
    pub(crate) fn start(
        id: u32,
        starter: &Starter,
        launched: Program,
        cols: u16,
        lines: u16,
        scrollback: usize,
        events: &Sender<Event>,
    ) -> io::Result<Pane> {
        let program = Path::new(launched.command.get_program())
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());
        let pty = starter.spawn(launched, size(cols, lines))?;
        let (input, inbox) = mpsc::channel::<Vec<u8>>();
        let opened = pty.reader().and_then(|reader| {
            let mut writer = pty.writer()?;
            let leader = pty.leader();
            let events = events.clone();
            thread::Builder::new()
                .name("dartel-mux-pane".into())
                .spawn(move || {
                    read(id, reader, &events);
                    let _ = events.send(Event::Exited(id, leader.wait()));
                })?;
            thread::Builder::new()
                .name("dartel-mux-input".into())
                .spawn(move || {
                    for bytes in inbox {
                        if writer.write_all(&bytes).is_err() {
                            return;
                        }
                    }
                })
        });
        if let Err(error) = opened {
            let _ = pty.hangup();
            return Err(error);
        }
        let mut term = Term::new(usize::from(lines), usize::from(cols), scrollback);
        term.set_clipboard_read(false);
        term.set_grapheme_clusters(false);
        let edits = EDITORS.contains(&program.as_str());
        Ok(Pane {
            pty,
            term,
            parser: Parser::new(),
            input,
            program,
            typed: None,
            heard: None,
            marked: false,
            edits,
        })
    }

    pub(crate) fn term(&self) -> &Term {
        &self.term
    }

    pub(crate) fn term_mut(&mut self) -> &mut Term {
        &mut self.term
    }

    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        self.heard = Some(Instant::now());
        let reply = self.term.take_reply();
        if !reply.is_empty() {
            self.send(reply);
        }
    }

    pub(crate) fn send(&self, bytes: Vec<u8>) {
        let _ = self.input.send(bytes);
    }

    pub(crate) fn enter(&mut self, bytes: Vec<u8>) {
        self.typed = Some(Typed {
            finished: self.term.finished(),
            at: Instant::now(),
        });
        self.send(bytes);
    }

    pub(crate) fn text(&self, take: Take) -> Option<String> {
        let tail = |lines| {
            self.term
                .tail(lines)
                .map_or_default(|span| self.term.text(span))
        };
        match take {
            Take::Screen => Some(tail(self.term.lines())),
            Take::Lines(lines) => Some(tail(lines as usize)),
            Take::Output => self
                .term
                .last_output()
                .map(|span| self.term.text(span).trim_end().to_owned()),
        }
    }

    pub(crate) fn watch(&self) -> Watch {
        Watch {
            sent: !self.settled(),
            rested: None,
        }
    }

    fn settled(&self) -> bool {
        self.typed
            .as_ref()
            .is_none_or(|typed| typed.finished != self.term.finished())
    }

    pub(crate) fn rests(&mut self, watch: &mut Watch, now: Instant) -> bool {
        self.marked = self.marked
            || self.term.running()
            || self.term.finished() > 0
            || self.term.prompt_before(usize::MAX).is_some();
        let busy = self.pty.busy();
        if self.marked {
            return self.settled() && !self.term.running() && (watch.sent || !busy);
        }
        let editing = !busy && self.pty.noncanonical();
        self.edits |= editing;
        if busy || self.edits && !editing {
            watch.rested = None;
            return false;
        }
        let rested = *watch.rested.get_or_insert(now);
        let Some(typed) = &self.typed else {
            return true;
        };
        let (since, quiet) = match self.heard {
            Some(heard) if editing && heard > typed.at => (rested, ANSWERED),
            Some(heard) if !editing => (rested.max(heard), SILENT),
            _ => (rested, SILENT),
        };
        now.saturating_duration_since(since.max(typed.at)) >= quiet
    }

    pub(crate) fn resize(&mut self, cols: u16, lines: u16) {
        let size = size(cols, lines);
        if self.term.cols() != usize::from(size.cols)
            || self.term.lines() != usize::from(size.lines)
        {
            self.term
                .resize(usize::from(size.lines), usize::from(size.cols));
            let _ = self.pty.resize(size);
        }
    }

    pub(crate) fn title(&self) -> &str {
        match self.term.title() {
            "" => &self.program,
            title => title,
        }
    }

    pub(crate) fn hangup(&self) {
        let _ = self.pty.hangup();
    }

    pub(crate) fn reap(mut self) {
        let _ = self.pty.wait();
    }
}
