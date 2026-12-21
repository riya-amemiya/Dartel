use std::io::Write;
use std::ops::Range;

use super::charset::Charset;
use super::grid::Grid;
use super::row::Row;
use super::{
    Attrs, Color, CursorShape, Modes, Progress, ProgressState, Rgb, Saved, Style, Term,
    default_tabs,
};

const FILLER: char = '\u{4E00}';

const ATTRS: [(Attrs, &str); 12] = [
    (Attrs::BOLD, "1"),
    (Attrs::DIM, "2"),
    (Attrs::ITALIC, "3"),
    (Attrs::UNDERLINE, "4"),
    (Attrs::DOUBLE_UNDERLINE, "4:2"),
    (Attrs::CURLY_UNDERLINE, "4:3"),
    (Attrs::DOTTED_UNDERLINE, "4:4"),
    (Attrs::DASHED_UNDERLINE, "4:5"),
    (Attrs::BLINK, "5"),
    (Attrs::INVERSE, "7"),
    (Attrs::HIDDEN, "8"),
    (Attrs::STRIKETHROUGH, "9"),
];

const PRIVATE: [(Modes, u16); 13] = [
    (Modes::APP_CURSOR, 1),
    (Modes::REVERSE_VIDEO, 5),
    (Modes::AUTOWRAP, 7),
    (Modes::CURSOR_VISIBLE, 25),
    (Modes::MOUSE_PRESS, 1000),
    (Modes::MOUSE_DRAG, 1002),
    (Modes::MOUSE_MOTION, 1003),
    (Modes::FOCUS, 1004),
    (Modes::MOUSE_UTF8, 1005),
    (Modes::MOUSE_SGR, 1006),
    (Modes::ALTERNATE_SCROLL, 1007),
    (Modes::BRACKETED_PASTE, 2004),
    (Modes::GRAPHEME, 2027),
];

fn plain(style: Style) -> Style {
    Style {
        background: style.background,
        ..Style::default()
    }
}

fn encoded(text: &str) -> Vec<u8> {
    text.bytes().fold(Vec::new(), |mut out, byte| {
        if matches!(byte, 0x21..=0x7E) && !matches!(byte, b'%' | b';') {
            out.push(byte);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

fn place(grid: &Grid, mark: &str) -> Option<usize> {
    (0..grid.lines()).find(|&line| match mark {
        "C" => grid.row(line).is_output(),
        "A" => grid.row(line).is_prompt(),
        "D;0" => true,
        _ => (0..=grid.history() + line)
            .rev()
            .map(|index| grid.absolute(index))
            .find(|row| row.is_prompt())
            .is_none_or(Row::is_failed),
    })
}

struct Snapshot<'a> {
    term: &'a Term,
    out: Vec<u8>,
    pen: Style,
    line: Option<usize>,
    column: Option<usize>,
    shell: (bool, Option<i32>),
}

impl Term {
    #[must_use]
    pub fn snapshot(&self) -> Vec<u8> {
        Snapshot {
            term: self,
            out: Vec::new(),
            pen: Style::default(),
            line: None,
            column: None,
            shell: (false, None),
        }
        .build()
    }
}

impl Snapshot<'_> {
    fn build(mut self) -> Vec<u8> {
        let term = self.term;
        let alternate = term.modes.contains(Modes::ALTERNATE);
        let (primary, secondary) = if alternate {
            (
                (
                    &term.inactive,
                    &term.inactive_saved,
                    &term.inactive_keyboard,
                ),
                (&term.grid, &term.saved, &term.keyboard),
            )
        } else {
            (
                (&term.grid, &term.saved, &term.keyboard),
                (
                    &term.inactive,
                    &term.inactive_saved,
                    &term.inactive_keyboard,
                ),
            )
        };
        self.out.extend_from_slice(b"\x1b[?2026h");
        self.colors();
        self.history(primary.0);
        for line in 0..primary.0.lines() {
            self.tags(primary.0.row(line), line);
        }
        self.status(primary.0);
        self.screen(primary.0);
        self.saved(primary.0, primary.1);
        self.keyboard(primary.2);
        self.out.extend_from_slice(b"\x1b[?1047h");
        self.forget();
        self.screen(secondary.0);
        self.saved(secondary.0, secondary.1);
        self.keyboard(secondary.2);
        if !alternate {
            self.out.extend_from_slice(b"\x1b[?1047l");
            self.forget();
        }
        self.texts();
        self.modes();
        self.cursor();
        self.out.extend_from_slice(b"\x1b[?2026l");
        self.out
    }

    fn forget(&mut self) {
        self.line = None;
        self.column = None;
    }

    fn at(&mut self, line: usize, column: usize) {
        if self.line != Some(line) {
            let _ = write!(self.out, "\x1b[{};{}H", line + 1, column + 1);
        } else if self.column != Some(column) {
            let _ = write!(self.out, "\x1b[{}G", column + 1);
        }
        self.line = Some(line);
        self.column = Some(column);
    }

    fn put(&mut self, c: char) {
        self.out
            .extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }

    fn sgr(&mut self, style: Style) {
        let wanted = Style {
            link: self.pen.link,
            ..style
        };
        if wanted == self.pen {
            return;
        }
        self.out.extend_from_slice(b"\x1b[0");
        for (attr, code) in ATTRS {
            if style.attrs.contains(attr) {
                let _ = write!(self.out, ";{code}");
            }
        }
        self.color(38, style.foreground);
        self.color(48, style.background);
        self.color(58, style.underline);
        self.out.push(b'm');
        self.pen = wanted;
    }

    fn color(&mut self, code: u8, color: Color) {
        let index = color.bits() as u8;
        let rgb = self.term.palette.resolve(color, Rgb::default());
        let _ = if color == Color::DEFAULT {
            Ok(())
        } else if color == Color::indexed(index) {
            write!(self.out, ";{code};5;{index}")
        } else {
            write!(self.out, ";{code};2;{};{};{}", rgb.r, rgb.g, rgb.b)
        };
    }

    fn link(&mut self, id: u16) {
        if id != self.pen.link {
            let _ = write!(
                self.out,
                "\x1b]8;;{}\x1b\\",
                self.term.link(id).unwrap_or_default()
            );
            self.pen.link = id;
        }
    }

    fn char(&mut self, row: &Row, line: usize, column: usize) {
        let cell = row.cell(column);
        let style = self.term.style(cell.style());
        self.at(line, column);
        self.sgr(style);
        self.link(style.link);
        let clustered = self.term.clustered(row, column);
        if clustered {
            self.out.extend_from_slice(b"\x1b[?2027h");
        }
        for c in cell.ch().into_iter().chain(row.marks(column)) {
            self.put(c);
        }
        if clustered {
            self.out.extend_from_slice(b"\x1b[?2027l");
        }
        let end = column + 1 + usize::from(cell.is_wide());
        self.column = (end < self.term.cols()).then_some(end);
    }

    fn filler(&mut self, style: Style, line: usize, column: usize, cols: usize) {
        self.at(line, column);
        self.sgr(style);
        self.link(style.link);
        self.put(FILLER);
        self.column = (column + 2 < cols).then_some(column + 2);
    }

    fn full(&self, row: &Row, column: usize) -> bool {
        let cell = row.cell(column);
        let style = self.term.style(cell.style());
        cell.is_blank() && style != plain(style)
    }

    fn cells(&mut self, row: &Row, line: usize, from: usize, to: usize, forced: Range<usize>) {
        let cols = self.term.cols();
        let tail = (0..cols)
            .rev()
            .take_while(|&column| self.full(row, column))
            .last()
            .filter(|&start| start > 0 && start <= to);
        for column in tail.into_iter().flat_map(|start| (start..cols).rev()) {
            self.filler(
                self.term.style(row.cell(column).style()),
                line,
                column - 1,
                cols,
            );
        }
        let mut column = from;
        let mut trick = false;
        while column < cols && (column < to || trick) {
            let cell = row.cell(column);
            let must = trick || forced.contains(&column) || tail == Some(column + 1);
            trick = false;
            if cell.is_spacer() || tail.is_some_and(|start| column >= start) {
                column += 1;
            } else if !cell.is_blank() {
                self.char(row, line, column);
                column += 1 + usize::from(cell.is_wide());
            } else if self.full(row, column) && column + 1 < cols {
                self.filler(self.term.style(cell.style()), line, column, cols);
                trick = true;
                column += 1;
            } else {
                let blank = plain(self.term.style(cell.style()));
                if blank == Style::default() && !must {
                    column += 1;
                    continue;
                }
                let end = (column + 1..cols)
                    .find(|&next| {
                        !row.cell(next).is_blank()
                            || self.full(row, next)
                            || plain(self.term.style(row.cell(next).style())) != blank
                    })
                    .unwrap_or(cols);
                self.at(line, column);
                self.sgr(blank);
                let _ = write!(self.out, "\x1b[{}X", end - column);
                column = end;
            }
        }
    }

    fn pending(&mut self, row: &Row, line: usize) {
        let cols = self.term.cols();
        let last = row.cell(cols - 1);
        if last.is_spacer() {
            self.char(row, line, cols - 2);
        } else if !last.is_blank() {
            self.char(row, line, cols - 1);
        }
    }

    fn wrap(&mut self, row: &Row, line: usize) {
        let cols = self.term.cols();
        let last = row.cell(cols - 1);
        if last.is_blank() {
            self.at(line, cols - 1);
            self.sgr(plain(self.term.style(last.style())));
        } else {
            self.pending(row, line);
        }
        self.put(FILLER);
        self.forget();
    }

    fn lost(&self, row: &Row) -> bool {
        self.full(row, self.term.cols() - 1)
    }

    fn history(&mut self, grid: &Grid) {
        let (lines, cols) = (grid.lines(), grid.cols());
        for index in 0..grid.history() {
            let row = grid.absolute(index);
            self.tags(row, 0);
            self.cells(row, 0, 0, cols, 0..0);
            if row.is_wrapped() {
                self.wrap(row, 0);
                if lines > 1 {
                    if self.lost(row) {
                        self.cells(row, 0, 0, cols, 0..0);
                    }
                    self.sgr(Style::default());
                    self.out.extend_from_slice(b"\x1b[S");
                }
                self.at(0, 0);
                self.sgr(Style::default());
                let _ = write!(self.out, "\x1b[{cols}X");
            } else {
                self.sgr(Style::default());
                self.out.extend_from_slice(b"\x1b[S");
            }
        }
    }

    fn screen(&mut self, grid: &Grid) {
        let (lines, cols) = (grid.lines(), grid.cols());
        for line in 0..lines {
            self.cells(grid.row(line), line, 0, cols, 0..0);
        }
        for line in (0..lines).filter(|&line| grid.row(line).is_wrapped()) {
            let row = grid.row(line);
            if line + 1 < lines {
                self.wrap(row, line);
                if self.lost(row) {
                    self.cells(row, line, 0, cols, 0..0);
                }
                self.cells(grid.row(line + 1), line + 1, 0, 2, 0..2);
            } else if lines > 2 {
                let _ = write!(self.out, "\x1b[1;{}r", lines - 1);
                self.forget();
                self.wrap(row, line);
                self.cells(row, line, 0, cols, 0..2);
                self.out.extend_from_slice(b"\x1b[r");
                self.forget();
            }
        }
    }

    fn tags(&mut self, row: &Row, line: usize) {
        if row.is_prompt() {
            self.at(line, 0);
            let _ = write!(self.out, "\x1b]133;{}\x1b\\", self.term.click.prompt_mark());
            self.shell.0 = false;
            if row.is_failed() {
                self.out.extend_from_slice(b"\x1b]133;D;1\x1b\\");
                self.shell = (false, Some(1));
            }
        }
        if row.is_output() {
            self.at(line, 0);
            self.out.extend_from_slice(b"\x1b]133;C");
            if let Some(command) = row.command() {
                self.out.extend_from_slice(b";cmdline_url=");
                self.out.extend_from_slice(&encoded(command));
            }
            self.out.extend_from_slice(b"\x1b\\");
            self.shell = (true, None);
        }
        if row.is_input() {
            self.at(line, usize::from(self.term.input).min(self.term.cols() - 1));
            self.out.extend_from_slice(b"\x1b]133;B\x1b\\");
        }
    }

    fn mark<'a>(&self, mark: &'a str) -> &'a str {
        if mark == "A" {
            self.term.click.prompt_mark()
        } else {
            mark
        }
    }

    fn status(&mut self, grid: &Grid) {
        let wanted = (self.term.running, self.term.status);
        let lines = grid.lines();
        if self.shell == wanted {
            return;
        }
        let marks = match wanted {
            (true, _) => vec!["C".to_owned()],
            (false, None) => vec!["C".to_owned(), "A".to_owned()],
            (false, Some(code)) => vec![format!("D;{code}")],
        };
        let places: Option<Vec<usize>> = marks.iter().map(|mark| place(grid, mark)).collect();
        if let Some(places) = places {
            for (mark, line) in marks.iter().zip(places) {
                self.at(line, 0);
                let mark = self.mark(mark);
                let _ = write!(self.out, "\x1b]133;{mark}\x1b\\");
            }
            self.shell = wanted;
            return;
        }
        let Some(line) = (0..lines)
            .rev()
            .find(|&line| grid.row(line).tags() == 0 && (line > 0 || lines == 1))
        else {
            return;
        };
        self.shell = wanted;
        if line + 1 < lines {
            let _ = write!(self.out, "\x1b[{};{}r", line, line + 1);
            self.forget();
        }
        self.at(line, 0);
        if wanted.1.is_some() {
            let _ = write!(self.out, "\x1b]133;{}\x1b\\", self.mark("A"));
        }
        for mark in marks {
            let mark = self.mark(&mark);
            let _ = write!(self.out, "\x1b]133;{mark}\x1b\\");
        }
        self.sgr(Style::default());
        self.out.extend_from_slice(b"\x1b[M");
        if line + 1 < lines {
            self.out.extend_from_slice(b"\x1b[r");
        }
        self.forget();
    }

    fn charsets(&mut self, charsets: [Charset; 4], shift: usize, on: bool) {
        for (slot, _) in charsets
            .iter()
            .enumerate()
            .filter(|&(_, &set)| set == Charset::DecSpecial)
        {
            self.out
                .extend_from_slice(&[0x1B, b'(' + slot as u8, if on { b'0' } else { b'B' }]);
        }
        if shift == 1 {
            self.out.push(if on { 0x0E } else { 0x0F });
        }
    }

    fn saved(&mut self, grid: &Grid, saved: &Saved) {
        if saved.origin {
            self.out.extend_from_slice(b"\x1b[?6h");
            self.forget();
        }
        let (line, row) = (saved.cursor.line, grid.row(saved.cursor.line));
        let cols = self.term.cols();
        let blank = saved.cursor.pending_wrap && row.cell(cols - 1).is_blank();
        self.at(line, saved.cursor.column);
        if blank {
            self.put(' ');
        } else if saved.cursor.pending_wrap {
            self.pending(row, line);
        }
        self.sgr(saved.pen);
        self.link(saved.pen.link);
        self.charsets(saved.charsets, saved.shift, true);
        self.out.extend_from_slice(b"\x1b7");
        self.charsets(saved.charsets, saved.shift, false);
        if blank {
            self.forget();
            self.cells(row, line, 0, cols, cols - 1..cols);
        }
        if saved.origin {
            self.out.extend_from_slice(b"\x1b[?6l");
            self.forget();
        }
    }

    fn keyboard(&mut self, stack: &[u8]) {
        for flags in stack {
            let _ = write!(self.out, "\x1b[>{flags}u");
        }
    }

    fn colors(&mut self) {
        let (palette, base) = (&self.term.palette, &self.term.base_palette);
        for index in (0..=u8::MAX).filter(|&index| palette.indexed(index) != base.indexed(index)) {
            let _ = write!(
                self.out,
                "\x1b]4;{index};{}\x1b\\",
                palette.indexed(index).to_spec()
            );
        }
        for (code, color, base) in [
            (10, palette.foreground, base.foreground),
            (11, palette.background, base.background),
            (12, palette.cursor, base.cursor),
        ] {
            if color != base {
                let _ = write!(self.out, "\x1b]{code};{}\x1b\\", color.to_spec());
            }
        }
    }

    fn texts(&mut self) {
        let term = self.term;
        if !term.title.is_empty() {
            let _ = write!(self.out, "\x1b]2;{}\x1b\\", term.title);
        }
        if let Some((host, path)) = &term.directory {
            let _ = write!(self.out, "\x1b]7;file://{host}");
            self.out.extend_from_slice(&encoded(path));
            self.out.extend_from_slice(b"\x1b\\");
        }
        if let Some(Progress { state, value }) = term.progress {
            let _ = match state {
                ProgressState::Normal => write!(self.out, "\x1b]9;4;1;{value}\x1b\\"),
                ProgressState::Error => write!(self.out, "\x1b]9;4;2;{value}\x1b\\"),
                ProgressState::Paused => write!(self.out, "\x1b]9;4;4;{value}\x1b\\"),
                ProgressState::Indeterminate => {
                    write!(self.out, "\x1b]9;4;1;{value}\x1b\\\x1b]9;4;3\x1b\\")
                }
            };
        }
    }

    fn modes(&mut self) {
        let term = self.term;
        for (on, action) in [(true, 'h'), (false, 'l')] {
            let list: Vec<String> = PRIVATE
                .iter()
                .filter(|&&(mode, _)| term.modes.contains(mode) == on)
                .map(|(_, number)| number.to_string())
                .collect();
            if !list.is_empty() {
                let _ = write!(self.out, "\x1b[?{}{action}", list.join(";"));
            }
        }
        let blinking = term.modes.contains(Modes::CURSOR_BLINK);
        if (term.cursor_shape, blinking) != (term.base_shape, term.base_blink) {
            let shape = match term.cursor_shape {
                CursorShape::Block => 1,
                CursorShape::Underline => 3,
                CursorShape::Bar => 5,
            };
            let _ = write!(self.out, "\x1b[{} q", shape + u8::from(!blinking));
        }
    }

    fn cursor(&mut self) {
        let term = self.term;
        let (lines, cols) = (term.lines(), term.cols());
        if term.tabs != default_tabs(cols) {
            self.out.extend_from_slice(b"\x1b[3g");
            for column in (0..cols).filter(|&column| term.tabs[column]) {
                let _ = write!(self.out, "\x1b[{}G\x1bH", column + 1);
            }
            self.column = None;
        }
        if (term.top, term.bottom) != (0, lines - 1) {
            let _ = write!(self.out, "\x1b[{};{}r", term.top + 1, term.bottom + 1);
            self.forget();
        }
        let (line, column) = (term.cursor.line, term.cursor.column);
        if term.modes.contains(Modes::ORIGIN) {
            let _ = write!(
                self.out,
                "\x1b[?6h\x1b[{};{}H",
                line.saturating_sub(term.top) + 1,
                column + 1
            );
            self.line = Some(line);
            self.column = Some(column);
        } else {
            self.at(line, column);
        }
        if term.cursor.pending_wrap
            && term.modes.contains(Modes::AUTOWRAP)
            && (!term.modes.contains(Modes::ORIGIN) || (term.top..=term.bottom).contains(&line))
        {
            self.pending(term.grid.row(line), line);
        }
        self.sgr(term.pen.style);
        self.link(term.pen.style.link);
        for (mode, code) in [(Modes::INSERT, 4), (Modes::NEWLINE, 20)] {
            if term.modes.contains(mode) {
                let _ = write!(self.out, "\x1b[{code}h");
            }
        }
        if term.modes.contains(Modes::APP_KEYPAD) {
            self.out.extend_from_slice(b"\x1b=");
        }
        self.charsets(term.charsets, term.shift, true);
    }
}
