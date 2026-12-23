use std::ops::Range;

use super::{CUT, MAX_MARKS, Row, reach};
use crate::cell::Cell;
use crate::placeholder::PLACEHOLDER;
use crate::style::StyleId;

impl Row {
    #[inline]
    fn wipe(&mut self, cols: usize, blank: Cell) {
        if self.cells.len() == cols && blank == Cell::default() {
            self.cells[..usize::from(self.used)].fill(blank);
        } else {
            self.refill(cols, blank);
        }
        self.used = reach(cols, blank);
        self.wide = false;
        self.tags = 0;
    }

    #[cold]
    #[inline(never)]
    fn refill(&mut self, cols: usize, blank: Cell) {
        self.cells.truncate(cols);
        self.cells.fill(blank);
        self.cells.resize(cols, blank);
    }

    pub(crate) fn clear(&mut self, cols: usize, blank: Cell) {
        let kept = self.tags & CUT;
        self.wipe(cols, blank);
        self.tags = kept;
        if let Some(extras) = &mut self.extras {
            extras.marks.clear();
            extras.tiles.retain(|tile| !tile.fragile);
            extras.command = None;
            self.prune();
        }
    }

    #[inline]
    pub(crate) fn reset(&mut self, cols: usize, blank: Cell) {
        self.wipe(cols, blank);
        self.extras = None;
    }

    pub(crate) fn resize(&mut self, cols: usize, blank: Cell) {
        if cols < self.cells.len() {
            self.release(cols..self.cells.len());
        }
        self.used = if cols > self.cells.len() {
            self.used.max(reach(cols, blank))
        } else {
            self.used.min(cols as u16)
        };
        self.cells.resize(cols, blank);
    }

    #[inline]
    pub(crate) fn write_ascii(&mut self, column: usize, bytes: &[u8], style: StyleId) {
        self.release(column..column + bytes.len());
        for (cell, &byte) in self.cells[column..column + bytes.len()]
            .iter_mut()
            .zip(bytes)
        {
            *cell = Cell::ascii(byte, style);
        }
        self.used = self.used.max((column + bytes.len()) as u16);
    }

    #[inline]
    pub(crate) fn write(&mut self, column: usize, c: char, width: usize, style: StyleId) {
        self.release(column..column + width);
        if width == 2 {
            self.cells[column] = Cell::wide(c, style);
            self.cells[column + 1] = Cell::spacer(style);
            self.wide = true;
        } else {
            self.cells[column] = Cell::narrow(c, style);
        }
        self.used = self.used.max((column + width) as u16);
    }

    #[inline]
    pub(crate) fn write_span(
        &mut self,
        column: usize,
        cols: usize,
        spans: impl Iterator<Item = (char, usize)>,
        style: StyleId,
    ) -> (usize, usize) {
        let fresh = self.extras.is_none() && column >= usize::from(self.used);
        let mut end = column;
        let mut taken = 0;
        let mut wide = false;
        for (c, width) in spans {
            if width == 0 || end + width >= cols {
                break;
            }
            if !fresh {
                self.release(end..end + width);
            }
            if width == 2 {
                self.cells[end..end + 2]
                    .copy_from_slice(&[Cell::wide(c, style), Cell::spacer(style)]);
                wide = true;
            } else {
                self.cells[end] = Cell::narrow(c, style);
            }
            end += width;
            taken += 1;
        }
        if taken > 0 {
            self.wide |= wide;
            self.used = self.used.max(end as u16);
        }
        (end, taken)
    }

    pub(crate) fn reshape(&mut self, column: usize, width: usize) {
        let cell = self.cells[column];
        let Some(c) = cell.ch() else {
            return;
        };
        let marks: Vec<char> = self.marks(column).collect();
        self.write(column, c, width, cell.style());
        for mark in marks {
            self.combine(column, mark);
        }
    }

    pub(crate) fn erase(&mut self, range: Range<usize>, blank: Cell) {
        self.release(range.clone());
        let used = usize::from(self.used);
        if blank != Cell::default() {
            self.used = self.used.max(range.end as u16);
            self.cells[range].fill(blank);
        } else if range.start < used {
            if range.end >= used {
                self.used = range.start as u16;
            }
            self.cells[range.start..range.end.min(used)].fill(blank);
        }
    }

    pub(crate) fn insert(&mut self, column: usize, count: usize, blank: Cell) {
        let cols = self.cells.len();
        let count = count.min(cols - column);
        if self.cells[column].is_spacer() {
            self.release(column..column + 1);
            self.cells[column] = blank;
        }
        self.cells[column..].rotate_right(count);
        self.cells[column..column + count].fill(blank);
        if self.cells[cols - 1].is_wide() {
            self.cells[cols - 1] = Cell::blank(self.cells[cols - 1].style());
        }
        self.used = cols as u16;
        if let Some(extras) = &mut self.extras {
            extras.marks.retain_mut(|(mark, _)| {
                if usize::from(*mark) >= column {
                    *mark += count as u16;
                }
                usize::from(*mark) < cols
            });
            self.prune();
        }
    }

    pub(crate) fn delete(&mut self, column: usize, count: usize, blank: Cell) {
        let cols = self.cells.len();
        let count = count.min(cols - column);
        self.release(column..column + count);
        self.cells[column..].rotate_left(count);
        self.cells[cols - count..].fill(blank);
        self.used = cols as u16;
        for (mark, _) in self.extras.iter_mut().flat_map(|extras| &mut extras.marks) {
            if usize::from(*mark) >= column + count {
                *mark -= count as u16;
            }
        }
    }

    pub(crate) fn combine(&mut self, column: usize, c: char) {
        let target = column - usize::from(column > 0 && self.cells[column].is_spacer());
        if self.cells[target].is_blank() || self.marks(target).count() == MAX_MARKS {
            return;
        }
        if self.cells[target].ch() != Some(PLACEHOLDER) {
            self.cells[target].mark();
        }
        self.extras
            .get_or_insert_default()
            .marks
            .push((target as u16, c));
    }

    #[inline]
    fn release(&mut self, range: Range<usize>) {
        if !range.is_empty()
            && (self.extras.is_some()
                || self.wide
                    && range.start < usize::from(self.used)
                    && (self.cells[range.start].is_spacer()
                        || self
                            .cells
                            .get(range.end)
                            .is_some_and(|cell| cell.is_spacer())))
        {
            self.detach(range);
        }
    }

    fn detach(&mut self, range: Range<usize>) {
        let start =
            range.start - usize::from(range.start > 0 && self.cells[range.start].is_spacer());
        let end = range.end
            + usize::from(
                self.cells
                    .get(range.end)
                    .is_some_and(|cell| cell.is_spacer()),
            );
        if start < range.start {
            self.cells[start] = Cell::blank(self.cells[start].style());
        }
        if end > range.end {
            self.cells[range.end] = Cell::blank(self.cells[range.end].style());
        }
        if let Some(extras) = &mut self.extras {
            extras
                .marks
                .retain(|&(mark, _)| !(start..end).contains(&usize::from(mark)));
            self.uncover(start..end);
            self.prune();
        }
    }
}
