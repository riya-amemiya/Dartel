use std::time::{Duration, Instant};

use super::{Attrs, Cell, Modes, Point, Scrolled, Span, Stamp, Term};

const OMITTED_NEWLINE: char = '\u{23ce}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputLine {
    Empty,
    Typed,
    Running,
    Unmarked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Armed,
    Missed,
    Running,
    Ended,
    Settled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captured {
    pub status: Option<i32>,
    pub elapsed: Duration,
    pub cut: bool,
    pub output: String,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    stamp: Stamp,
    line: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Start {
    place: Place,
    at: Instant,
}

#[derive(Clone, Debug, Default)]
pub(super) enum Trace {
    #[default]
    Idle,
    Armed(Place),
    Missed,
    Running(Start),
    Ended(Start, Captured),
    Settled(Captured),
}

impl Term {
    #[must_use]
    pub fn input_line(&self) -> InputLine {
        if self.running || self.stage() != Stage::Idle {
            return InputLine::Running;
        }
        let cursor = self.cursor_line();
        let marked = (0..=cursor).rev().find(|&line| {
            let row = self.grid.absolute(line);
            row.is_input() || row.is_output()
        });
        let Some(input) = marked.filter(|&line| {
            self.grid.absolute(line).is_input() && !self.modes.contains(Modes::ALTERNATE)
        }) else {
            return InputLine::Unmarked;
        };
        let (column, wrapping) = (self.cursor.column, self.cursor.pending_wrap);
        let reached = (cursor - input) * self.cols() + column + usize::from(wrapping);
        if reached == usize::from(self.input)
            && (wrapping || self.grid.row(self.cursor.line).cell(column).is_blank())
        {
            InputLine::Empty
        } else {
            InputLine::Typed
        }
    }

    pub fn trace(&mut self) {
        self.rewrap();
        self.outbox.trace = Trace::Armed(self.place());
    }

    pub fn untrace(&mut self) {
        self.outbox.trace = Trace::Idle;
    }

    #[must_use]
    pub fn stage(&self) -> Stage {
        match self.outbox.trace {
            Trace::Idle => Stage::Idle,
            Trace::Armed(_) => Stage::Armed,
            Trace::Missed => Stage::Missed,
            Trace::Running(_) => Stage::Running,
            Trace::Ended(..) => Stage::Ended,
            Trace::Settled(_) => Stage::Settled,
        }
    }

    pub fn take_captured(&mut self) -> Option<Captured> {
        match std::mem::take(&mut self.outbox.trace) {
            Trace::Running(start) => {
                self.rewrap();
                Some(self.capture(start))
            }
            Trace::Ended(_, captured) | Trace::Settled(captured) => Some(captured),
            Trace::Idle | Trace::Armed(_) | Trace::Missed => None,
        }
    }

    pub(super) fn trace_mark(&mut self, mark: u8) {
        if self.stage() != Stage::Idle {
            self.rewrap();
        }
        self.outbox.trace = match (mark, std::mem::take(&mut self.outbox.trace)) {
            (b'A', Trace::Armed(place)) if self.below(place) => Trace::Missed,
            (b'C', Trace::Armed(_) | Trace::Missed) => Trace::Running(Start {
                place: self.place(),
                at: Instant::now(),
            }),
            (b'C', Trace::Ended(start, _)) => Trace::Running(start),
            (b'A' | b'D', Trace::Running(start)) => Trace::Ended(start, self.capture(start)),
            (b'B', Trace::Ended(_, captured)) => Trace::Settled(captured),
            (_, trace) => trace,
        };
    }

    fn cursor_line(&self) -> usize {
        self.grid.history() + self.cursor.line
    }

    fn place(&self) -> Place {
        Place {
            stamp: self.grid.stamp(),
            line: self.cursor_line(),
        }
    }

    fn below(&self, place: Place) -> bool {
        self.grid
            .scrolled_since(place.stamp)
            .is_some_and(|Scrolled { dropped, .. }| place.line < self.cursor_line() + dropped)
    }

    fn capture(&self, start: Start) -> Captured {
        let last = if self.modes.contains(Modes::ALTERNATE) {
            self.grid.total() - 1
        } else {
            self.cursor_line()
        };
        let (line, cut) = self.output_start(start.place, last);
        Captured {
            status: self.status,
            elapsed: start.at.elapsed(),
            cut,
            output: self.text(Span {
                start: Point { line, column: 0 },
                end: self.output_end(last),
            }),
        }
    }

    fn output_start(&self, place: Place, last: usize) -> (usize, bool) {
        let row = |line: usize| self.grid.absolute(line);
        match self.grid.scrolled_since(place.stamp) {
            Some(Scrolled { dropped, .. }) if dropped > place.line => (0, true),
            Some(Scrolled { dropped, .. }) => {
                let line = place.line - dropped;
                let top = place.stamp.history().saturating_sub(dropped);
                let kept = row(line).is_output() || (top..line).any(|above| row(above).is_input());
                (if kept { line } else { top }, false)
            }
            None => (0..=last)
                .rev()
                .find(|&line| row(line).is_output() || row(line).is_input())
                .map_or((0, self.grid.history() == self.history_limit), |line| {
                    (line + usize::from(!row(line).is_output()), false)
                }),
        }
    }

    fn output_end(&self, last: usize) -> Point {
        let blank = |cell: &Cell| cell.ch().is_none_or(|c| c == ' ');
        let row = |line: usize| self.grid.absolute(line);
        last.checked_sub(1)
            .filter(|&above| {
                self.cursor.column == 0
                    && row(above).is_wrapped()
                    && row(last).row().cells().iter().all(blank)
            })
            .and_then(|above| {
                let above_row = row(above).row();
                let cells = above_row.cells();
                let column = cells.iter().rposition(|cell| !blank(cell))?;
                self.stands_for_newline(cells[column])
                    .then(|| column.checked_sub(1))
                    .flatten()
                    .map(|column| Point {
                        line: above,
                        column,
                    })
            })
            .unwrap_or(Point {
                line: last,
                column: self.cols() - 1,
            })
    }

    fn stands_for_newline(&self, cell: Cell) -> bool {
        let attrs = self.style(cell.style()).attrs;
        match cell.ch() {
            Some('%' | '#') => attrs.contains(Attrs::BOLD) && attrs.contains(Attrs::INVERSE),
            Some(OMITTED_NEWLINE) => true,
            _ => false,
        }
    }
}
