use crate::replay::Mark;
use crate::{Cursor, Modes, Term};

impl Term {
    #[inline]
    pub(crate) fn scroll_up(&mut self, count: usize) {
        let blank = self.blank();
        let kept = self
            .grid
            .scroll_up(self.top, self.bottom, count, blank, true);
        if self.display_offset > 0 {
            self.display_offset = (self.display_offset + kept).min(self.grid.history());
        }
        if !self.damage.full {
            self.scroll_damage(count);
        }
    }

    #[cold]
    fn scroll_damage(&mut self, count: usize) {
        if self.display_offset == 0 && self.top == 0 && self.bottom + 1 == self.grid.lines() {
            self.damage.scroll(count);
        } else {
            self.damage.full = true;
        }
    }

    pub(crate) fn scroll_down(&mut self, count: usize) {
        let blank = self.blank();
        self.grid.scroll_down(self.top, self.bottom, count, blank);
        self.damage.full = true;
    }

    pub(crate) fn insert_lines(&mut self, count: usize) {
        if (self.top..=self.bottom).contains(&self.cursor.line) {
            let blank = self.blank();
            self.grid
                .scroll_down(self.cursor.line, self.bottom, count, blank);
            self.carriage_return();
            self.damage.full = true;
        }
    }

    pub(crate) fn delete_lines(&mut self, count: usize) {
        if (self.top..=self.bottom).contains(&self.cursor.line) {
            let blank = self.blank();
            self.grid
                .scroll_up(self.cursor.line, self.bottom, count, blank, false);
            self.carriage_return();
            self.damage.full = true;
        }
    }

    pub(crate) fn insert_chars(&mut self, count: usize) {
        let blank = self.blank();
        let Cursor { line, column, .. } = self.cursor;
        self.grid.row_mut(line).insert(column, count, blank);
        self.cursor.pending_wrap = false;
        self.touch(line);
    }

    pub(crate) fn delete_chars(&mut self, count: usize) {
        let blank = self.blank();
        let Cursor { line, column, .. } = self.cursor;
        self.grid.row_mut(line).delete(column, count, blank);
        self.cursor.pending_wrap = false;
        self.touch(line);
    }

    pub(crate) fn erase_chars(&mut self, count: usize) {
        let blank = self.blank();
        let Cursor { line, column, .. } = self.cursor;
        let end = column.saturating_add(count).min(self.cols());
        self.grid.row_mut(line).erase(column..end, blank);
        self.cursor.pending_wrap = false;
        self.touch(line);
    }

    pub(crate) fn erase_line(&mut self, mode: u16) {
        let blank = self.blank();
        let Cursor { line, column, .. } = self.cursor;
        let cols = self.cols();
        let range = match mode {
            0 => column..cols,
            1 => 0..column + 1,
            2 => 0..cols,
            _ => return,
        };
        if range.end == cols {
            self.grid.row_mut(line).set_wrapped(false);
        }
        self.grid.row_mut(line).erase(range, blank);
        self.cursor.pending_wrap = false;
        self.touch(line);
    }

    pub(crate) fn erase_display(&mut self, mode: u16) {
        let blank = self.blank();
        let Cursor { line, column, .. } = self.cursor;
        let (lines, cols) = (self.lines(), self.cols());
        match mode {
            0 => {
                self.grid.row_mut(line).set_wrapped(false);
                self.grid.row_mut(line).erase(column..cols, blank);
                for below in line + 1..lines {
                    self.grid.row_mut(below).clear(cols, blank);
                }
            }
            1 => {
                for above in 0..line {
                    self.grid.row_mut(above).clear(cols, blank);
                }
                self.grid.row_mut(line).erase(0..column + 1, blank);
            }
            2 => {
                self.clear_relatives();
                self.grid.clear(blank);
            }
            3 => {
                self.grid.clear_history();
                self.display_offset = 0;
                if !self.modes.contains(Modes::ALTERNATE) {
                    self.outbox.marks.note(Mark::Clear);
                }
            }
            _ => return,
        }
        self.cursor.pending_wrap = false;
        self.damage.full = true;
    }

    pub(crate) fn set_scroll_region(&mut self, top: usize, bottom: usize) {
        let top = top.max(1) - 1;
        let bottom = if bottom == 0 {
            self.lines()
        } else {
            bottom.min(self.lines())
        } - 1;
        if top < bottom {
            self.top = top;
            self.bottom = bottom;
            self.move_to(0, 0);
        }
    }
}
