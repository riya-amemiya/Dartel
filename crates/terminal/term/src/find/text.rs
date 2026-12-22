use dartel_search::Query;

use super::{Finder, Point, Selection, Span, push_cells};
use crate::Term;

impl Term {
    #[must_use]
    pub fn tail(&self, lines: usize) -> Option<Span> {
        let last = (0..self.grid.total())
            .rev()
            .find(|&index| self.grid.absolute(index).occupied() > 0)?;
        (lines > 0).then(|| Span {
            start: Point {
                line: (last + 1).saturating_sub(lines),
                column: 0,
            },
            end: Point {
                line: last,
                column: self.cols() - 1,
            },
        })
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
        let mut bytes = Vec::new();
        for line in span.start.line..=span.end.line.min(self.grid.total() - 1) {
            let row = self.grid.absolute(line);
            let first = if line == span.start.line {
                span.start.column
            } else {
                0
            };
            let last = if line == span.end.line {
                (span.end.column + 1).min(row.occupied())
            } else {
                row.occupied()
            };
            if first < last {
                push_cells(&mut bytes, row, first..last);
            }
            if line != span.end.line && !row.is_wrapped() {
                bytes.push(b'\n');
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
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
        let cells = self.grid.absolute(line.min(self.grid.total() - 1)).cells();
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
            let row = self.grid.absolute(line);
            let columns = self.block_columns(line, span);
            let last = columns.end.min(row.occupied());
            if columns.start < last {
                push_cells(&mut bytes, row, columns.start..last);
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}
