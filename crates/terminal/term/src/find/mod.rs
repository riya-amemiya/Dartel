mod finder;
mod fresh;
mod link;
mod prompt;
mod stream;
mod text;
mod watch;

pub use finder::Finder;
pub use link::path_candidate;
pub use watch::Seen;

use std::borrow::Cow;
use std::ops::Range;

use super::{Cell, Grid, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: Point,
    pub end: Point,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fresh {
    pub text: String,
    pub lost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptClick {
    Arrows(isize),
    Report(Point),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Stream(Span),
    Block(Span),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Path(String),
}

impl Span {
    #[must_use]
    pub fn block(anchor: Point, head: Point) -> Span {
        Span {
            start: Point {
                line: anchor.line.min(head.line),
                column: anchor.column.min(head.column),
            },
            end: Point {
                line: anchor.line.max(head.line),
                column: anchor.column.max(head.column),
            },
        }
    }
}

#[inline]
fn push_char(bytes: &mut Vec<u8>, c: char) {
    if c.is_ascii() {
        bytes.push(c as u8);
    } else {
        bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
}

pub(super) fn push_cells(
    bytes: &mut Vec<u8>,
    cells: &[Cell],
    marks: &[(u16, char)],
    columns: Range<usize>,
) {
    for (column, cell) in columns.clone().zip(&cells[columns]) {
        if cell.is_spacer() {
            continue;
        }
        push_char(bytes, cell.ch().unwrap_or(' '));
        if cell.is_marked() {
            for &(_, mark) in marks.iter().filter(|(at, _)| usize::from(*at) == column) {
                push_char(bytes, mark);
            }
        }
    }
}

fn push_columns(bytes: &mut Vec<u8>, row: &Row, columns: Range<usize>) {
    push_cells(bytes, row.cells(), row.mark_entries(), columns);
}

struct Cells<'a> {
    grid: &'a Grid,
    line: usize,
    row: Cow<'a, Row>,
}

impl<'a> Cells<'a> {
    fn new(grid: &'a Grid, line: usize) -> Cells<'a> {
        Cells {
            grid,
            line,
            row: grid.absolute(line).row(),
        }
    }

    fn at(&mut self, line: usize, column: usize) -> Cell {
        if line != self.line {
            *self = Cells::new(self.grid, line);
        }
        self.row.cell(column)
    }
}

fn width_at(row: &Row, column: usize) -> usize {
    let cell = row.cells()[column];
    cell.ch().map_or(1, char::len_utf8)
        + if cell.is_marked() {
            row.marks(column).map(char::len_utf8).sum()
        } else {
            0
        }
}
