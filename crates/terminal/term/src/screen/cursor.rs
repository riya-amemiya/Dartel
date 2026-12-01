use crate::{Cursor, Modes, Saved, Term};

impl Term {
    #[inline]
    pub(crate) fn linefeed(&mut self) {
        self.cursor.pending_wrap = false;
        if self.cursor.line == self.bottom {
            self.scroll_up(1);
        } else if self.cursor.line + 1 < self.lines() {
            self.cursor.line += 1;
        }
    }

    pub(crate) fn reverse_index(&mut self) {
        self.cursor.pending_wrap = false;
        if self.cursor.line == self.top {
            self.scroll_down(1);
        } else if self.cursor.line > 0 {
            self.cursor.line -= 1;
        }
    }

    #[inline]
    pub(crate) fn carriage_return(&mut self) {
        self.cursor.column = 0;
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn backspace(&mut self) {
        self.cursor.column = self.cursor.column.saturating_sub(1);
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn tab(&mut self, count: usize) {
        for _ in 0..count {
            self.cursor.column = (self.cursor.column + 1..self.cols())
                .find(|&column| self.tabs[column])
                .unwrap_or(self.cols() - 1);
            if self.cursor.column + 1 == self.cols() {
                break;
            }
        }
    }

    pub(crate) fn back_tab(&mut self, count: usize) {
        self.cursor.pending_wrap = false;
        for _ in 0..count {
            self.cursor.column = (0..self.cursor.column)
                .rev()
                .find(|&column| self.tabs[column])
                .unwrap_or(0);
            if self.cursor.column == 0 {
                break;
            }
        }
    }

    pub(crate) fn set_tab(&mut self) {
        self.tabs[self.cursor.column] = true;
    }

    pub(crate) fn clear_tabs(&mut self, mode: u16) {
        match mode {
            0 => self.tabs[self.cursor.column] = false,
            3 => self.tabs.fill(false),
            _ => {}
        }
    }

    pub(crate) fn move_to(&mut self, line: usize, column: usize) {
        let (first, last) = if self.modes.contains(Modes::ORIGIN) {
            (self.top, self.bottom)
        } else {
            (0, self.lines() - 1)
        };
        self.cursor.line = first.saturating_add(line).min(last);
        self.move_to_column(column);
    }

    pub(crate) fn move_to_line(&mut self, line: usize) {
        self.move_to(line, self.cursor.column);
    }

    pub(crate) fn move_to_column(&mut self, column: usize) {
        self.cursor.column = column.min(self.cols() - 1);
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn move_up(&mut self, count: usize) {
        self.cursor.line =
            self.cursor
                .line
                .saturating_sub(count)
                .max(if self.cursor.line >= self.top {
                    self.top
                } else {
                    0
                });
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn move_down(&mut self, count: usize) {
        self.cursor.line =
            self.cursor
                .line
                .saturating_add(count)
                .min(if self.cursor.line <= self.bottom {
                    self.bottom
                } else {
                    self.lines() - 1
                });
        self.cursor.pending_wrap = false;
    }

    pub(crate) fn move_left(&mut self, count: usize) {
        self.move_to_column(self.cursor.column.saturating_sub(count));
    }

    pub(crate) fn move_right(&mut self, count: usize) {
        self.move_to_column(self.cursor.column.saturating_add(count));
    }

    pub(crate) fn cursor_position(&self) -> (usize, usize) {
        (
            self.cursor.line
                - if self.modes.contains(Modes::ORIGIN) {
                    self.top.min(self.cursor.line)
                } else {
                    0
                },
            self.cursor.column,
        )
    }

    pub(crate) fn save_cursor(&mut self) {
        self.saved = Saved {
            cursor: self.cursor,
            pen: self.pen.style,
            charsets: self.charsets,
            shift: self.shift,
            origin: self.modes.contains(Modes::ORIGIN),
        };
    }

    pub(crate) fn restore_cursor(&mut self) {
        self.cursor = Cursor {
            line: self.saved.cursor.line.min(self.lines() - 1),
            column: self.saved.cursor.column.min(self.cols() - 1),
            pending_wrap: self.saved.cursor.pending_wrap,
        };
        self.pen.style = self.saved.pen;
        self.restyle();
        self.charsets = self.saved.charsets;
        self.shift = self.saved.shift;
        self.modes.set(Modes::ORIGIN, self.saved.origin);
        self.refresh_fast_print();
    }
}
