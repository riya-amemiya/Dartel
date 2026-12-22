use std::io::Write;
use std::sync::Arc;

use super::commands::parsed;
use super::links::Kept;
use super::replay::Mark;
use super::row::{CUT, FAILED, INPUT, OUTPUT, PROMPT, Started};
use super::{
    Click, ClipboardQuery, ClipboardReads, MAX_COMMAND_BYTES, MAX_LINK_BYTES, Modes, Point,
    Progress, ProgressState, Rgb, Span, Term,
};

fn number(bytes: &[u8]) -> Option<u8> {
    parsed(bytes)
}

fn color(bytes: &[u8]) -> Option<Rgb> {
    Rgb::parse(std::str::from_utf8(bytes).ok()?)
}

fn unescaped(text: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let decoded = text
            .get(index + 1..index + 3)
            .filter(|pair| text[index] == b'%' && pair.iter().all(u8::is_ascii_hexdigit))
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        bytes.push(decoded.unwrap_or(text[index]));
        index += if decoded.is_some() { 3 } else { 1 };
    }
    bytes
}

fn location(uri: &[u8]) -> Option<(String, String)> {
    let rest = uri.strip_prefix(b"file://")?;
    let (host, path) = rest.split_at(rest.iter().position(|&byte| byte == b'/')?);
    Some((
        String::from_utf8_lossy(host).into_owned(),
        String::from_utf8_lossy(&unescaped(path)).into_owned(),
    ))
}

fn parameter<'a>(rest: &[&'a [u8]], name: &[u8]) -> Option<&'a [u8]> {
    rest.iter().find_map(|param| param.strip_prefix(name))
}

fn command_line(encoded: &[u8]) -> Option<Arc<str>> {
    Some(encoded)
        .filter(|encoded| encoded.len() <= MAX_COMMAND_BYTES * 3)
        .map(unescaped)
        .filter(|command| !command.is_empty() && command.len() <= MAX_COMMAND_BYTES)
        .map(|command| String::from_utf8_lossy(&command).into())
}

impl Term {
    pub(super) fn operating_system_command(&mut self, params: &[&[u8]], bell_terminated: bool) {
        let terminator = if bell_terminated { "\x07" } else { "\x1b\\" };
        match params {
            [b"0" | b"2", title @ ..] if !title.is_empty() => {
                self.title = String::from_utf8_lossy(&title.join(&b';')).into_owned();
                self.outbox.title_changed = true;
            }
            [b"7", uri @ ..] => {
                if let Some(directory) = location(&uri.join(&b';')) {
                    self.directory = Some(directory);
                }
            }
            [b"8", _, uri @ ..] => {
                self.pen.style.link = self.link_id(&String::from_utf8_lossy(&uri.join(&b';')));
                self.restyle();
            }
            [b"4", pairs @ ..] => {
                for &[index, spec] in pairs.as_chunks::<2>().0 {
                    self.palette_command(index, spec, terminator);
                }
            }
            [b"9", b"4", rest @ ..] => self.progress_command(rest),
            [b"9", _, ..] | [b"777", b"notify", ..] => self.outbox.bell = true,
            [b"10", spec, ..] => {
                self.palette.foreground =
                    self.dynamic_color(10, self.palette.foreground, spec, terminator);
            }
            [b"11", spec, ..] => {
                self.palette.background =
                    self.dynamic_color(11, self.palette.background, spec, terminator);
            }
            [b"12", spec, ..] => {
                self.palette.cursor = self.dynamic_color(12, self.palette.cursor, spec, terminator);
            }
            [b"52", _, data] if *data != b"?" => {
                if let Some(text) = hc_internal::base64::decode(data)
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok())
                {
                    self.outbox.clipboard = Some(text);
                }
            }
            [b"52", _, b"?"] if self.outbox.clipboard_reads == ClipboardReads::Answered => {
                self.outbox.clipboard_query = Some(ClipboardQuery { bell_terminated });
            }
            [b"1337", rest @ ..] => self.iterm_command(rest),
            [b"133", kind, rest @ ..] if !self.modes.contains(Modes::ALTERNATE) => {
                self.shell_mark(kind, rest);
            }
            [b"104"] | [b"104", b""] => {
                for index in 0..=u8::MAX {
                    self.palette
                        .set_indexed(index, self.base_palette.indexed(index));
                }
                self.damage.full = true;
            }
            [b"104", indexes @ ..] => {
                for index in indexes.iter().filter_map(|index| number(index)) {
                    self.palette
                        .set_indexed(index, self.base_palette.indexed(index));
                }
                self.damage.full = true;
            }
            [b"110", ..] => {
                self.palette.foreground = self.base_palette.foreground;
                self.damage.full = true;
            }
            [b"111", ..] => {
                self.palette.background = self.base_palette.background;
                self.damage.full = true;
            }
            [b"112", ..] => {
                self.palette.cursor = self.base_palette.cursor;
                self.damage.full = true;
            }
            _ => {}
        }
    }

    fn link_id(&mut self, uri: &str) -> u16 {
        if uri.is_empty() || uri.len() > MAX_LINK_BYTES {
            return 0;
        }
        if let Some(id) = self.links.id(uri) {
            return id;
        }
        if self.links.is_full() {
            self.release_links();
        }
        self.links.insert(uri)
    }

    fn release_links(&mut self) {
        let mut kept = Kept::new();
        for pen in [self.pen.interned, self.saved.pen, self.inactive_saved.pen] {
            kept.keep(pen.link);
        }
        for row in self.grid.rows().rev().chain(self.inactive.rows().rev()) {
            if kept.is_full() {
                break;
            }
            for run in row
                .cells()
                .chunk_by(|cell, next| cell.style() == next.style())
            {
                kept.keep(self.styles.get(run[0].style()).link);
            }
        }
        self.links.retain(&kept);
        if kept.is_full() {
            self.styles.unlink(&kept);
            self.damage.full = true;
        }
    }

    fn shell_mark(&mut self, kind: &[u8], rest: &[&[u8]]) {
        let line = self.cursor.line;
        match kind.first() {
            Some(b'A') => {
                self.running = false;
                self.commands.end(None);
                self.click = Click::from_params(rest);
                if self.progress.take().is_some() {
                    self.outbox.progress_changed = true;
                }
                self.grid.row_mut(line).tag(PROMPT);
                self.outbox.marks.note(Mark::End);
            }
            Some(b'B') => {
                self.input = (self.cursor.column + usize::from(self.cursor.pending_wrap)) as u16;
                self.grid.row_mut(line).tag(INPUT);
            }
            Some(b'C') => {
                self.running = true;
                self.click = Click::Off;
                self.status = None;
                let command = parameter(rest, b"cmdline_url=").and_then(command_line);
                let number = parameter(rest, b"number=")
                    .and_then(parsed)
                    .filter(|_| !self.commands.running())
                    .unwrap_or_else(|| {
                        let typed = command.clone().or_else(|| self.typed());
                        self.commands.start(typed)
                    });
                let row = self.grid.row_mut(line);
                row.tag(OUTPUT);
                row.set_command(Started {
                    number,
                    line: command,
                });
                self.outbox.marks.note(Mark::Start);
            }
            Some(b'D') => {
                self.running = false;
                self.finished = self.finished.wrapping_add(1);
                let code = rest
                    .first()
                    .and_then(|code| std::str::from_utf8(code).ok())
                    .and_then(|code| code.parse::<i64>().ok());
                self.status = code.and_then(|code| i32::try_from(code).ok());
                self.commands.end(self.status);
                if code.is_some_and(|code| code != 0) && self.grid.tag_prompt(line, FAILED) {
                    self.damage.full = true;
                }
            }
            Some(b'H') => self
                .commands
                .restore(rest, rest.get(5).copied().and_then(command_line)),
            _ => {}
        }
        if let Some(&mark) = kind.first() {
            self.trace_mark(mark);
        }
    }

    fn typed(&self) -> Option<Arc<str>> {
        let command = self.grid.history() + self.cursor.line;
        let input = (0..command)
            .rev()
            .find(|&index| self.grid.absolute(index).tags() & !CUT != 0)
            .filter(|&index| self.grid.absolute(index).is_input())?;
        let text = self.text(Span {
            start: Point {
                line: input,
                column: usize::from(self.input),
            },
            end: Point {
                line: command - 1,
                column: self.cols() - 1,
            },
        });
        Some(text.trim())
            .filter(|text| !text.is_empty() && text.len() <= MAX_COMMAND_BYTES)
            .map(Arc::from)
    }

    fn progress_command(&mut self, rest: &[&[u8]]) {
        let value = rest
            .get(1)
            .and_then(|value| number(value))
            .map(|value| value.min(100));
        let kept = || {
            value
                .or(self.progress.map(|progress| progress.value))
                .unwrap_or(0)
        };
        let state = match rest.first().copied().unwrap_or_default() {
            b"" | b"0" => None,
            b"1" => Some((ProgressState::Normal, value.unwrap_or(0))),
            b"2" => Some((ProgressState::Error, kept())),
            b"3" => Some((
                ProgressState::Indeterminate,
                self.progress.map_or(0, |progress| progress.value),
            )),
            b"4" => Some((ProgressState::Paused, kept())),
            _ => return,
        };
        self.progress = state.map(|(state, value)| Progress { state, value });
        self.outbox.progress_changed = true;
    }

    fn palette_command(&mut self, index: &[u8], spec: &[u8], terminator: &str) {
        let Some(index) = number(index) else {
            return;
        };
        if spec == b"?" {
            let _ = write!(
                self.outbox.reply,
                "\x1b]4;{index};{}{terminator}",
                self.palette.indexed(index).to_spec()
            );
        } else if let Some(rgb) = color(spec) {
            self.palette.set_indexed(index, rgb);
            self.damage.full = true;
        }
    }

    fn dynamic_color(&mut self, code: u8, current: Rgb, spec: &[u8], terminator: &str) -> Rgb {
        if spec == b"?" {
            let _ = write!(
                self.outbox.reply,
                "\x1b]{code};{}{terminator}",
                current.to_spec()
            );
            return current;
        }
        self.damage.full = true;
        color(spec).unwrap_or(current)
    }
}
