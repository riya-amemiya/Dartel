use std::collections::VecDeque;
use std::ops::Range;

use dartel_search::{Query, find_from};

use super::{Point, Span, push_cells, width_at};
use crate::{Row, Stamp, Term};

#[derive(Clone, Debug, Default)]
pub struct Finder {
    query: Option<Query>,
    text: Vec<u8>,
    origin: usize,
    starts: VecDeque<usize>,
    stamp: Option<Stamp>,
    hits: VecDeque<Range<usize>>,
    scanned: usize,
    scratch: Vec<u8>,
}

fn push_row(bytes: &mut Vec<u8>, row: &Row) {
    push_cells(bytes, row, 0..row.occupied());
    if !row.is_wrapped() {
        bytes.push(b'\n');
    }
}

fn column_at(row: &Row, offset: usize) -> usize {
    let mut remaining = offset;
    for (column, cell) in row.cells()[..row.occupied()].iter().enumerate() {
        if cell.is_spacer() {
            continue;
        }
        let width = width_at(row, column);
        if remaining < width {
            return column;
        }
        remaining -= width;
    }
    row.occupied().saturating_sub(1)
}

impl Finder {
    pub fn set_query(&mut self, query: Option<Query>) {
        self.query = query;
        self.hits.clear();
        self.scanned = self.start_of(0);
    }

    pub fn scan(&mut self, limit: usize) {
        let end = self.end();
        let room = limit.saturating_sub(self.hits.len());
        let Some(query) = self
            .query
            .as_ref()
            .filter(|_| room > 0 && self.scanned < end)
        else {
            return;
        };
        let found = find_from(query, &self.text, self.scanned - self.origin, room);
        self.scanned = match found.last() {
            Some(last) if found.len() == room => self.origin + last.end(),
            _ => end,
        };
        self.hits.extend(
            found
                .into_iter()
                .map(|hit| self.origin + hit.start()..self.origin + hit.end()),
        );
    }

    #[must_use]
    pub fn pending(&self, limit: usize) -> bool {
        self.query.is_some() && self.hits.len() < limit && self.scanned < self.end()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.hits.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    #[must_use]
    pub fn line(&self, index: usize) -> Option<usize> {
        self.hits.get(index).map(|hit| self.line_of(hit.start))
    }

    #[must_use]
    pub fn span(&self, term: &Term, index: usize) -> Option<Span> {
        self.hits.get(index).map(|hit| self.span_of(term, hit))
    }

    #[must_use]
    pub fn spans(&self, term: &Term, lines: Range<usize>) -> Vec<Span> {
        let (low, high) = (self.start_of(lines.start), self.start_of(lines.end));
        let first = self.hits.partition_point(|hit| hit.end <= low);
        let last = self.hits.partition_point(|hit| hit.start < high).max(first);
        self.hits
            .range(first..last)
            .map(|hit| self.span_of(term, hit))
            .collect()
    }

    fn end(&self) -> usize {
        self.origin + self.text.len()
    }

    fn start_of(&self, row: usize) -> usize {
        self.starts.get(row).copied().unwrap_or_else(|| self.end())
    }

    fn bytes_of(&self, row: usize) -> &[u8] {
        &self.text[self.start_of(row) - self.origin..self.start_of(row + 1) - self.origin]
    }

    fn line_of(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1)
    }

    fn locate(&self, term: &Term, offset: usize) -> Point {
        let line = self.line_of(offset);
        Point {
            line,
            column: column_at(
                term.grid.absolute(line.min(term.grid.total() - 1)),
                offset - self.start_of(line),
            ),
        }
    }

    fn span_of(&self, term: &Term, hit: &Range<usize>) -> Span {
        Span {
            start: self.locate(term, hit.start),
            end: self.locate(term, hit.end - 1),
        }
    }

    fn drop_rows(&mut self, count: usize) -> usize {
        if count >= self.starts.len() {
            let removed = self.hits.len();
            self.origin = self.end();
            self.text.clear();
            self.starts.clear();
            self.hits.clear();
            self.scanned = self.origin;
            return removed;
        }
        self.starts.drain(..count);
        let front = self.start_of(0);
        let removed = self.hits.partition_point(|hit| hit.start < front);
        self.hits.drain(..removed);
        self.scanned = self.scanned.max(front);
        if (front - self.origin) * 2 > self.text.len() {
            self.text.drain(..front - self.origin);
            self.origin = front;
        }
        removed
    }

    fn reread(&mut self, term: &Term, settled: usize) {
        let total = term.grid.total();
        let mut row = settled.min(self.starts.len());
        let mut scratch = std::mem::take(&mut self.scratch);
        while row < total.min(self.starts.len()) {
            scratch.clear();
            push_row(&mut scratch, term.grid.absolute(row));
            if scratch != self.bytes_of(row) {
                break;
            }
            row += 1;
        }
        self.scratch = scratch;
        if row == total && row == self.starts.len() {
            return;
        }
        self.text.truncate(self.start_of(row) - self.origin);
        self.starts.truncate(row);
        for index in row..total {
            self.starts.push_back(self.end());
            push_row(&mut self.text, term.grid.absolute(index));
        }
        let first = (0..row)
            .rev()
            .find(|&index| self.bytes_of(index).last() == Some(&b'\n'))
            .map_or(0, |index| index + 1);
        let from = self.start_of(first);
        let kept = self.hits.partition_point(|hit| hit.start < from);
        self.hits.truncate(kept);
        self.scanned = self.scanned.min(from);
    }
}

impl Term {
    pub fn follow(&self, finder: &mut Finder) -> usize {
        let (dropped, settled) = match finder
            .stamp
            .and_then(|stamp| Some((stamp, self.grid.scrolled_since(stamp)?)))
        {
            Some((stamp, scrolled)) => (
                scrolled.dropped,
                stamp.history().saturating_sub(scrolled.dropped),
            ),
            None => (usize::MAX, 0),
        };
        let removed = finder.drop_rows(dropped);
        finder.reread(self, settled);
        finder.stamp = Some(self.grid.stamp());
        removed
    }
}
