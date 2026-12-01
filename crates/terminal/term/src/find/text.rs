use dartel_search::{Query, find_all};

use super::{Point, Span, push_cells, width_at};
use crate::{Row, Term};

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
        let mut bytes = Vec::new();
        let mut starts = Vec::with_capacity(self.grid.total());
        for row in self.grid.rows() {
            starts.push(bytes.len());
            push_cells(&mut bytes, row, 0..row.occupied());
            if !row.is_wrapped() {
                bytes.push(b'\n');
            }
        }
        find_all(query, &bytes, limit)
            .into_iter()
            .map(|found| Span {
                start: self.locate(&starts, found.start()),
                end: self.locate(&starts, found.end() - 1),
            })
            .collect()
    }

    fn locate(&self, starts: &[usize], offset: usize) -> Point {
        let line = starts.partition_point(|&start| start <= offset) - 1;
        Point {
            line,
            column: column_at(self.grid.absolute(line), offset - starts[line]),
        }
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
