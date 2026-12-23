use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use dartel_search::Piece;

use crate::Grid;
use crate::history::Sealed;

#[derive(Clone, Debug)]
struct Sheet {
    start: usize,
    first: usize,
    text: Arc<[u8]>,
    ends: Vec<u32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Stream {
    sheets: VecDeque<Sheet>,
    front: usize,
    start: usize,
    first: usize,
    text: Vec<u8>,
    ends: Vec<usize>,
}

impl Sheet {
    fn start_of(&self, row: usize) -> usize {
        self.start
            + row
                .checked_sub(1)
                .map_or(0, |above| self.ends[above] as usize)
    }
}

impl Stream {
    pub(super) fn end(&self) -> usize {
        self.start + self.text.len()
    }

    pub(super) fn rows(&self) -> usize {
        self.first + self.ends.len() - self.front
    }

    pub(super) fn start_of(&self, row: usize) -> usize {
        if row >= self.rows() {
            return self.end();
        }
        let number = self.front + row;
        match number.checked_sub(self.first) {
            Some(0) => self.start,
            Some(row) => self.ends[row - 1],
            None => {
                let sheet = &self.sheets[self
                    .sheets
                    .partition_point(|sheet| sheet.first + sheet.ends.len() <= number)];
                sheet.start_of(number - sheet.first)
            }
        }
    }

    pub(super) fn bytes_of(&self, row: usize) -> &[u8] {
        let range = self.start_of(row)..self.start_of(row + 1);
        let (start, text) = if range.start < self.start {
            let sheet = &self.sheets[self.sheet_at(range.start)];
            (sheet.start, &sheet.text[..])
        } else {
            (self.start, &self.text[..])
        };
        &text[range.start - start..range.end - start]
    }

    pub(super) fn line_of(&self, offset: usize) -> usize {
        let number = if offset < self.start {
            let sheet = &self.sheets[self.sheet_at(offset)];
            sheet.first
                + sheet
                    .ends
                    .partition_point(|&end| sheet.start + end as usize <= offset)
        } else {
            self.first + self.ends.partition_point(|&end| end <= offset)
        };
        number
            .saturating_sub(self.front)
            .min(self.rows().saturating_sub(1))
    }

    fn sheet_at(&self, offset: usize) -> usize {
        self.sheets
            .partition_point(|sheet| sheet.start + sheet.text.len() <= offset)
    }

    pub(super) fn pieces(&self, bytes: &Range<usize>) -> Vec<Piece<'_>> {
        self.sheets
            .range(self.sheet_at(bytes.start)..)
            .map(|sheet| Piece {
                start: sheet.start,
                text: &sheet.text,
            })
            .chain([Piece {
                start: self.start,
                text: &self.text,
            }])
            .take_while(|piece| piece.start < bytes.end)
            .collect()
    }

    pub(super) fn restart(&mut self, grid: &Grid) {
        let (rows, bytes) = grid.lead();
        let start = self.end() + bytes;
        *self = Stream {
            front: rows,
            start,
            first: rows,
            ..Stream::default()
        };
    }

    pub(super) fn drop_rows(&mut self, count: usize) {
        self.front += count;
        while self
            .sheets
            .front()
            .is_some_and(|sheet| sheet.first + sheet.ends.len() <= self.front)
        {
            self.sheets.pop_front();
        }
        let gone = self.front.saturating_sub(self.first);
        if gone > 0 && (self.ends[gone - 1] - self.start) * 2 > self.text.len() {
            self.cut(gone);
        }
    }

    fn cut(&mut self, rows: usize) {
        let start = self.ends[rows - 1];
        self.text.drain(..start - self.start);
        self.ends.drain(..rows);
        self.start = start;
        self.first += rows;
    }

    pub(super) fn truncate(&mut self, row: usize) {
        self.text.truncate(self.start_of(row) - self.start);
        self.ends.truncate(self.front + row - self.first);
    }

    pub(super) fn extend(&mut self, grid: &Grid) {
        self.share(grid);
        for index in self.rows()..grid.total() {
            grid.absolute(index).push_text(&mut self.text);
            self.ends.push(self.start + self.text.len());
        }
    }

    fn share(&mut self, grid: &Grid) {
        let sealed: Vec<Sealed> = grid.sealed(self.first.saturating_sub(self.front)).collect();
        let whole = sealed
            .iter()
            .rposition(|block| block.text.ends_with(b"\n"))
            .map_or(0, |last| last + 1);
        for blocks in sealed[..whole].split_inclusive(|block| block.text.ends_with(b"\n")) {
            let first = self.front + blocks[0].index - blocks[0].skipped;
            let shared = if let [block] = blocks {
                self.absorb(first, Arc::clone(block.text), block.ends().collect())
            } else {
                let texts: Vec<&[u8]> = blocks.iter().map(|block| &block.text[..]).collect();
                let ends = blocks
                    .iter()
                    .scan(0, |base, block| {
                        let start = *base;
                        *base += block.text.len() as u32;
                        Some(block.ends().map(move |end| start + end))
                    })
                    .flatten()
                    .collect();
                self.absorb(first, texts.concat().into(), ends)
            };
            if !shared {
                return;
            }
        }
    }

    fn absorb(&mut self, first: usize, text: Arc<[u8]>, ends: Vec<u32>) -> bool {
        if first > self.first {
            self.cut(first - self.first);
        }
        let end_of = |rows: usize| rows.checked_sub(1).map_or(0, |last| ends[last] as usize);
        let lead = self.first - first;
        let rows = ends.len() - lead;
        let known = rows.min(self.ends.len());
        let Some(start) = self.start.checked_sub(end_of(lead)) else {
            return false;
        };
        let read = known
            .checked_sub(1)
            .map_or(self.start, |last| self.ends[last]);
        if start + end_of(lead + known) != read {
            return false;
        }
        if self.ends.len() > rows {
            self.cut(rows);
        } else {
            self.first += rows;
            self.start = start + text.len();
            self.text.clear();
            self.ends.clear();
        }
        self.sheets.push_back(Sheet {
            start,
            first,
            text,
            ends,
        });
        true
    }
}
