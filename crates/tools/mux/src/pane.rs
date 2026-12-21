use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::thread;

use dartel_pty::{Pty, Size};
use dartel_term::Term;
use dartel_vt::Parser;

use crate::server::Event;

const READ: usize = 1 << 16;

pub(crate) struct Pane {
    pty: Pty,
    term: Term,
    parser: Parser,
    input: Sender<Vec<u8>>,
    program: String,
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
        command: Command,
        cols: u16,
        lines: u16,
        scrollback: usize,
        events: &Sender<Event>,
    ) -> io::Result<Pane> {
        let program = Path::new(command.get_program())
            .file_name()
            .map_or_default(|name| name.to_string_lossy().into_owned());
        let pty = Pty::spawn(command, size(cols, lines))?;
        let (input, inbox) = mpsc::channel::<Vec<u8>>();
        let started = pty.reader().and_then(|reader| {
            let mut writer = pty.writer()?;
            let leader = pty.leader();
            let events = events.clone();
            thread::Builder::new()
                .name("dartel-mux-pane".into())
                .spawn(move || {
                    read(id, reader, &events);
                    let _ = leader.wait();
                    let _ = events.send(Event::Exited(id));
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
        if let Err(error) = started {
            let _ = pty.hangup();
            return Err(error);
        }
        let mut term = Term::new(usize::from(lines), usize::from(cols), scrollback);
        term.set_clipboard_read(false);
        term.set_grapheme_clusters(false);
        Ok(Pane {
            pty,
            term,
            parser: Parser::new(),
            input,
            program,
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
        let reply = self.term.take_reply();
        if !reply.is_empty() {
            self.send(reply);
        }
    }

    pub(crate) fn send(&self, bytes: Vec<u8>) {
        let _ = self.input.send(bytes);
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
