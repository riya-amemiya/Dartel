use dartel_vt::Parser;

use super::find::push_cells;
use super::graphics::Graphics;
use super::row::{CUT, Row};
use super::{Grid, Modes, Point, Saved, Span, Style, Term};

const STEP: usize = 1 << 10;
const KEPT: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Start,
    Clear,
    Reset,
    End,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Marks {
    followed: bool,
    latest: Option<Mark>,
}

fn screen_start(grid: &Grid) -> usize {
    let top = grid.history();
    (top..grid.total())
        .rev()
        .find(|&index| grid.absolute(index).is_output())
        .or_else(|| {
            (0..top)
                .rev()
                .take_while(|&above| grid.absolute(above).is_wrapped())
                .last()
        })
        .unwrap_or(top)
}

impl Marks {
    pub(super) fn note(&mut self, mark: Mark) {
        if self.followed {
            self.latest = Some(match (self.latest, mark) {
                (Some(Mark::Reset), Mark::Clear | Mark::End) | (Some(Mark::Clear), Mark::End) => {
                    Mark::Reset
                }
                _ => mark,
            });
        }
    }

    pub(super) fn is_pending(&self) -> bool {
        self.latest.is_some()
    }

    pub(super) fn take(&mut self) -> Option<Mark> {
        self.latest.take()
    }
}

#[derive(Clone, Debug)]
pub struct Replay {
    parser: Parser,
    term: Term,
    started: bool,
}

impl Replay {
    pub fn advance(&mut self, bytes: &[u8], text: &mut Vec<u8>) {
        for step in bytes.chunks(STEP) {
            self.parser.advance(&mut self.term, step);
            self.term.outbox.reply.clear();
            self.started |= !self.term.holds_output_row();
            let grid = self.term.primary();
            if grid.history() > 2 * KEPT {
                self.write(grid.history() - KEPT, text);
                self.term.primary_mut().trim_history(KEPT);
            }
        }
    }

    pub fn resize(&mut self, lines: usize, cols: usize) {
        self.term.resize(lines, cols);
    }

    pub fn finish(mut self, cut: bool, text: &mut Vec<u8>) {
        let (grid, cursor) = (self.term.primary(), self.term.primary_cursor());
        let end = if cut {
            screen_start(grid)
        } else {
            (0..=cursor)
                .find(|&index| grid.absolute(index).is_prompt())
                .unwrap_or(cursor + 1)
        };
        self.write(end, text);
    }

    fn write(&mut self, count: usize, text: &mut Vec<u8>) {
        for row in self.term.primary().rows().take(count) {
            self.started |= row.is_output();
            if self.started {
                push_cells(text, row, 0..row.occupied());
                if !row.is_wrapped() {
                    text.push(b'\n');
                }
            }
        }
    }
}

impl Term {
    pub fn follow_output(&mut self, followed: bool) {
        self.outbox.marks = Marks {
            followed,
            latest: self.outbox.marks.take().filter(|_| followed),
        };
    }

    #[inline]
    pub fn take_mark(&mut self) -> Option<Mark> {
        self.outbox.marks.take()
    }

    #[must_use]
    pub fn replay(&self, parser: &Parser, history: bool) -> Replay {
        let alternate = self.modes.contains(Modes::ALTERNATE);
        let mut term = Term {
            grid: self.grid.replica(history, !alternate),
            inactive: self.inactive.replica(history, alternate),
            cursor: self.cursor,
            saved: Saved {
                pen: Style::default(),
                ..self.saved
            },
            inactive_saved: Saved {
                pen: Style::default(),
                ..self.inactive_saved
            },
            modes: self.modes,
            top: self.top,
            bottom: self.bottom,
            tabs: self.tabs.clone(),
            charsets: self.charsets,
            shift: self.shift,
            ambiguous: self.ambiguous,
            graphemes: self.graphemes,
            cluster: self.cluster,
            last_char: self.last_char,
            graphics: Graphics::sealed(self.graphics.cell()),
            ..Term::new(self.lines(), self.cols(), usize::MAX)
        };
        term.refresh_fast_print();
        Replay {
            parser: parser.clone(),
            started: !term.holds_output_row(),
            term,
        }
    }

    pub fn cut_output(&mut self) {
        let start = screen_start(self.primary());
        self.primary_mut().cut(start);
    }

    #[must_use]
    pub fn output_after_cut(&self) -> (bool, String) {
        let cursor = self.grid.history() + self.cursor.line;
        let cut = (0..=cursor)
            .rev()
            .find(|&index| self.grid.absolute(index).tags() & CUT != 0);
        let start = cut.unwrap_or(0);
        let end = (start..=cursor)
            .find(|&index| self.grid.absolute(index).is_prompt())
            .unwrap_or(cursor + 1);
        let text = if start < end {
            self.text(Span {
                start: Point {
                    line: start,
                    column: 0,
                },
                end: Point {
                    line: end - 1,
                    column: self.cols() - 1,
                },
            })
        } else {
            String::new()
        };
        (cut.is_some(), text)
    }

    fn holds_output_row(&self) -> bool {
        self.primary().rows().any(Row::is_output)
    }

    fn primary_cursor(&self) -> usize {
        if self.modes.contains(Modes::ALTERNATE) {
            self.inactive.history() + self.inactive_saved.cursor.line
        } else {
            self.grid.history() + self.cursor.line
        }
    }

    fn primary(&self) -> &Grid {
        if self.modes.contains(Modes::ALTERNATE) {
            &self.inactive
        } else {
            &self.grid
        }
    }

    fn primary_mut(&mut self) -> &mut Grid {
        if self.modes.contains(Modes::ALTERNATE) {
            &mut self.inactive
        } else {
            &mut self.grid
        }
    }
}
