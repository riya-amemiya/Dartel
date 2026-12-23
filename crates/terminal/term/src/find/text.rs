use dartel_search::Query;

use super::{Finder, Point, Selection, Span, push_columns};
use crate::{Grid, Modes, Row, Term};

pub(super) fn copy(grid: &Grid, span: Span) -> Vec<u8> {
    let mut bytes = Vec::new();
    for line in span.start.line..=span.end.line.min(grid.total() - 1) {
        let row = grid.absolute(line);
        let occupied = row.occupied();
        let first = if line == span.start.line {
            span.start.column
        } else {
            0
        };
        let last = if line == span.end.line {
            (span.end.column + 1).min(occupied)
        } else {
            occupied
        };
        if (first, last) == (0, occupied) {
            row.push_shown(&mut bytes);
        } else if first < last {
            push_columns(&mut bytes, &row.row(), first..last);
        }
        if line != span.end.line && !row.is_wrapped() {
            bytes.push(b'\n');
        }
    }
    bytes
}

pub(super) fn rows(grid: &Grid, first: usize, last: usize) -> Span {
    Span {
        start: Point {
            line: first,
            column: 0,
        },
        end: Point {
            line: last,
            column: grid.cols() - 1,
        },
    }
}

impl Term {
    #[must_use]
    pub fn tail(&self, lines: usize) -> Option<Span> {
        let last = self.grid.last_text()?;
        (lines > 0).then(|| rows(&self.grid, (last + 1).saturating_sub(lines), last))
    }

    #[must_use]
    pub fn search(&self, query: &Query, limit: usize) -> Vec<Span> {
        let mut finder = Finder::default();
        self.follow(&mut finder);
        finder.set_query(Some(query.clone()));
        finder.scan(limit);
        finder.spans(self, 0..self.grid.total())
    }

    #[must_use]
    pub fn text(&self, span: Span) -> String {
        String::from_utf8_lossy(&copy(&self.grid, span)).into_owned()
    }

    #[must_use]
    pub fn command_output(&self, number: u64) -> Option<String> {
        let grid = if self.modes.contains(Modes::ALTERNATE) {
            &self.inactive
        } else {
            &self.grid
        };
        let start = (0..grid.total())
            .rev()
            .find(|&index| grid.absolute(index).command_number() == Some(number))?;
        if grid.absolute(start).is_prompt() {
            return Some(String::new());
        }
        let next = (start + 1..grid.total())
            .find(|&index| {
                let row = grid.absolute(index);
                row.is_prompt() || row.is_output()
            })
            .unwrap_or(grid.total());
        Some(String::from_utf8_lossy(&copy(grid, rows(grid, start, next - 1))).into_owned())
    }

    #[must_use]
    pub fn selected(&self, selection: Selection) -> String {
        match selection {
            Selection::Stream(span) => self.text(span),
            Selection::Block(span) => self.block_text(span),
        }
    }

    #[must_use]
    pub fn block_columns(&self, line: usize, span: Span) -> std::ops::Range<usize> {
        let row = self.grid.absolute(line.min(self.grid.total() - 1)).row();
        self.columns_in(&row, span)
    }

    fn columns_in(&self, row: &Row, span: Span) -> std::ops::Range<usize> {
        let cells = row.cells();
        let start = span.start.column
            - usize::from(
                span.start.column > 0
                    && cells
                        .get(span.start.column)
                        .is_some_and(|cell| cell.is_spacer()),
            );
        let end = (span.end.column
            + 1
            + usize::from(
                cells
                    .get(span.end.column)
                    .is_some_and(|cell| cell.is_wide()),
            ))
        .min(self.cols());
        start..end
    }

    #[must_use]
    pub fn block_text(&self, span: Span) -> String {
        let mut bytes = Vec::new();
        for line in span.start.line..=span.end.line.min(self.grid.total() - 1) {
            if line != span.start.line {
                bytes.push(b'\n');
            }
            let row = self.grid.absolute(line).row();
            let columns = self.columns_in(&row, span);
            let last = columns.end.min(row.occupied());
            if columns.start < last {
                push_columns(&mut bytes, &row, columns.start..last);
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}
