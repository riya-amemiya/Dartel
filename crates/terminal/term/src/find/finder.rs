use std::collections::VecDeque;
use std::ops::Range;

use dartel_search::{Match, Query, find_before, find_from};

use super::stream::Stream;
use super::{Point, Span, width_at};
use crate::{Row, Stamp, Term};

#[derive(Clone, Debug, Default)]
pub struct Finder {
    query: Option<Query>,
    stream: Stream,
    stamp: Option<Stamp>,
    hits: VecDeque<Range<usize>>,
    scanned: Range<usize>,
    current: Option<usize>,
    scratch: Vec<u8>,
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
        self.restart(self.stream.end());
    }

    pub fn scan(&mut self, limit: usize) {
        if self.hits.is_empty() {
            let blank = self.scanned.clone();
            self.scanned = self.stream.end()..self.stream.end();
            self.scan_older(blank.end, limit);
            if self.scanned.start <= blank.end {
                self.scanned.start = blank.start;
            }
        }
        self.scan_newer(limit.saturating_sub(self.ahead()));
        self.scan_older(
            self.stream.start_of(0),
            limit.saturating_sub(self.hits.len()),
        );
        self.select(self.index());
    }

    pub fn step(&mut self, forward: bool, limit: usize) {
        if let Some(index) = self.index() {
            let next = if forward {
                self.newer(index, limit)
            } else {
                self.older(index, limit)
            };
            self.select(Some(next));
        }
    }

    #[must_use]
    pub fn pending(&self, limit: usize) -> bool {
        self.query.is_some()
            && (self.scanned.end < self.stream.end() && self.ahead() < limit
                || self.scanned.start > self.stream.start_of(0) && self.hits.len() < limit)
    }

    #[must_use]
    pub fn partial(&self) -> bool {
        self.query.is_some()
            && (self.scanned.start > self.stream.start_of(0)
                || self.scanned.end < self.stream.end())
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
    pub fn position(&self) -> usize {
        self.index().map_or(0, |index| index + 1)
    }

    #[must_use]
    pub fn line(&self) -> Option<usize> {
        self.current.map(|at| self.stream.line_of(at))
    }

    #[must_use]
    pub fn spans(&self, term: &Term, lines: Range<usize>) -> Vec<Span> {
        self.kept(&(self.stream.start_of(lines.start)..self.stream.start_of(lines.end)))
            .map(|hit| self.span_of(term, hit))
            .collect()
    }

    #[must_use]
    pub fn marks(&self, term: &Term, lines: Range<usize>) -> (Option<Span>, Vec<Span>) {
        let shown = self.shown(lines);
        (
            shown
                .iter()
                .find(|hit| Some(hit.start) == self.current)
                .map(|hit| self.span_of(term, hit)),
            shown.iter().map(|hit| self.span_of(term, hit)).collect(),
        )
    }

    fn restart(&mut self, at: usize) {
        self.hits.clear();
        self.scanned = at..at;
        self.current = None;
    }

    fn select(&mut self, index: Option<usize>) {
        self.current = index
            .and_then(|index| self.hits.get(index))
            .map(|hit| hit.start);
    }

    fn index(&self) -> Option<usize> {
        let last = self.hits.len().checked_sub(1)?;
        Some(self.current.map_or(last, |at| {
            self.hits
                .partition_point(|hit| hit.start <= at)
                .saturating_sub(1)
        }))
    }

    fn ahead(&self) -> usize {
        self.hits.len() - self.index().unwrap_or(0)
    }

    fn newer(&mut self, index: usize, limit: usize) -> usize {
        if index + 1 == self.hits.len() {
            self.scan_newer(limit);
        }
        if index + 1 < self.hits.len() {
            return index + 1;
        }
        if self.scanned.start > self.stream.start_of(0) {
            self.restart(self.stream.start_of(0));
            self.scan_newer(limit);
        }
        0
    }

    fn older(&mut self, index: usize, limit: usize) -> usize {
        if index > 0 {
            return index - 1;
        }
        let found = self.scan_older(self.stream.start_of(0), limit);
        if found > 0 {
            return found - 1;
        }
        if self.scanned.end < self.stream.end() {
            self.restart(self.stream.end());
            self.scan_older(self.stream.start_of(0), limit);
        }
        self.hits.len().saturating_sub(1)
    }

    fn scan_newer(&mut self, limit: usize) {
        let end = self.stream.end();
        let Some(query) = self
            .query
            .as_ref()
            .filter(|_| limit > 0 && self.scanned.end < end)
        else {
            return;
        };
        let from = self.scanned.end;
        let found = find_from(query, &self.stream.pieces(&(from..end)), from, limit);
        self.scanned.end = match found.last() {
            Some(last) if found.len() == limit => last.end(),
            _ => end,
        };
        self.hits.extend(found.iter().map(Match::range));
    }

    fn scan_older(&mut self, floor: usize, limit: usize) -> usize {
        let Some(query) = self
            .query
            .as_ref()
            .filter(|_| limit > 0 && self.scanned.start > floor)
        else {
            return 0;
        };
        let bytes = floor..self.scanned.start;
        let found = find_before(query, &self.stream.pieces(&bytes), bytes, limit);
        self.scanned.start = match found.first() {
            Some(first) if found.len() == limit => first.start(),
            _ => floor,
        };
        for hit in found.iter().rev() {
            self.hits.push_front(hit.range());
        }
        found.len()
    }

    fn kept(&self, bytes: &Range<usize>) -> impl Iterator<Item = &Range<usize>> {
        let first = self.hits.partition_point(|hit| hit.end <= bytes.start);
        let last = self
            .hits
            .partition_point(|hit| hit.start < bytes.end)
            .max(first);
        self.hits.range(first..last)
    }

    fn shown(&self, lines: Range<usize>) -> Vec<Range<usize>> {
        let bytes = self.stream.start_of(lines.start)..self.stream.start_of(lines.end);
        if self.scanned.start <= bytes.start && bytes.end <= self.scanned.end {
            return self.kept(&bytes).cloned().collect();
        }
        let first = self.line_start(lines.start, lines.start.saturating_sub(lines.len()));
        self.query
            .iter()
            .flat_map(|query| {
                let bytes = self.stream.start_of(first)..bytes.end;
                find_before(query, &self.stream.pieces(&bytes), bytes, usize::MAX)
            })
            .map(|hit| hit.range())
            .filter(|hit| hit.end > bytes.start)
            .collect()
    }

    fn line_start(&self, row: usize, floor: usize) -> usize {
        (floor..row)
            .rev()
            .find(|&index| self.stream.bytes_of(index).last() == Some(&b'\n'))
            .map_or(floor, |index| index + 1)
    }

    fn locate(&self, term: &Term, offset: usize) -> Point {
        let line = self.stream.line_of(offset);
        Point {
            line,
            column: column_at(
                &term.grid.absolute(line.min(term.grid.total() - 1)).row(),
                offset - self.stream.start_of(line),
            ),
        }
    }

    fn span_of(&self, term: &Term, hit: &Range<usize>) -> Span {
        Span {
            start: self.locate(term, hit.start),
            end: self.locate(term, hit.end - 1),
        }
    }

    fn drop_rows(&mut self, term: &Term, count: usize) {
        if count >= self.stream.rows() {
            self.stream.restart(&term.grid);
            self.restart(self.stream.end());
            return;
        }
        self.stream.drop_rows(count);
        let front = self.stream.start_of(0);
        let removed = self.hits.partition_point(|hit| hit.start < front);
        self.hits.drain(..removed);
        self.scanned = self.scanned.start.max(front)..self.scanned.end.max(front);
        self.current = self.current.map(|at| at.max(front));
    }

    fn reread(&mut self, term: &Term, settled: usize) {
        let total = term.grid.total();
        let known = self.stream.rows();
        let mut row = settled.min(known);
        let mut scratch = std::mem::take(&mut self.scratch);
        while row < total.min(known) {
            scratch.clear();
            term.grid.absolute(row).push_text(&mut scratch);
            if scratch != self.stream.bytes_of(row) {
                break;
            }
            row += 1;
        }
        self.scratch = scratch;
        if row == total && row == known {
            return;
        }
        let current = self.current.map(|at| {
            (
                self.stream.line_of(at),
                at - self.stream.start_of(self.stream.line_of(at)),
            )
        });
        self.stream.truncate(row);
        self.stream.extend(&term.grid);
        self.current = current.map(|(line, offset)| self.stream.start_of(line) + offset);
        let from = self.stream.start_of(self.line_start(row, 0));
        let kept = self.hits.partition_point(|hit| hit.start < from);
        self.hits.truncate(kept);
        self.scanned = self.scanned.start.min(from)..self.scanned.end.min(from);
    }
}

impl Term {
    pub fn follow(&self, finder: &mut Finder) {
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
        finder.drop_rows(self, dropped);
        finder.reread(self, settled);
        finder.stamp = Some(self.grid.stamp());
    }
}
