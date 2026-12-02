use std::ops::ControlFlow;

use dartel_search::url_at;

use super::{Point, Span, Target, push_cells, width_at};
use crate::{Cell, Term};

const SEPARATORS: &str = " \t\"'`()[]{}<>|;,";
const SCHEMES: [&str; 5] = ["http://", "https://", "ftp://", "file://", "mailto:"];

#[must_use]
pub fn path_candidate(word: &str) -> &str {
    (0..2).fold(
        word.trim_end_matches([':', '.', ',']),
        |text, _| match text.rsplit_once(':') {
            Some((head, digits))
                if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                head
            }
            _ => text,
        },
    )
}

fn worded(cell: Cell) -> bool {
    cell.is_spacer() || cell.ch().is_some_and(|c| !SEPARATORS.contains(c))
}

impl Term {
    fn logical(&self, line: usize) -> (usize, usize) {
        let line = line.min(self.grid.total() - 1);
        let first = (0..line)
            .rev()
            .find(|&above| !self.grid.absolute(above).is_wrapped())
            .map_or(0, |above| above + 1);
        let last = (line..self.grid.total() - 1)
            .find(|&below| !self.grid.absolute(below).is_wrapped())
            .unwrap_or(self.grid.total() - 1);
        (first, last)
    }

    #[must_use]
    pub fn word_at(&self, point: Point) -> Option<Span> {
        self.run_at(point, worded)
    }

    #[must_use]
    pub fn next_word(&self, point: Point) -> Option<Point> {
        (self.index_of(point) + 1..self.grid.total() * self.cols())
            .find(|&index| self.starts_word(index))
            .map(|index| self.point_of(index))
    }

    #[must_use]
    pub fn previous_word(&self, point: Point) -> Option<Point> {
        (0..self.index_of(point))
            .rev()
            .find(|&index| self.starts_word(index))
            .map(|index| self.point_of(index))
    }

    fn index_of(&self, point: Point) -> usize {
        point.line.min(self.grid.total() - 1) * self.cols() + point.column.min(self.cols() - 1)
    }

    fn point_of(&self, index: usize) -> Point {
        Point {
            line: index / self.cols(),
            column: index % self.cols(),
        }
    }

    fn starts_word(&self, index: usize) -> bool {
        let cols = self.cols();
        let inside = |index: usize| worded(self.grid.absolute(index / cols).cells()[index % cols]);
        inside(index)
            && (index == 0
                || !inside(index - 1)
                || (index.is_multiple_of(cols)
                    && !self.grid.absolute(index / cols - 1).is_wrapped()))
    }

    fn run_at(&self, point: Point, within: impl Fn(Cell) -> bool) -> Option<Span> {
        let cols = self.cols();
        let (first, last) = self.logical(point.line);
        let inside =
            |index: usize| within(self.grid.absolute(first + index / cols).cells()[index % cols]);
        let origin = (point.line.min(last) - first) * cols + point.column.min(cols - 1);
        let limit = (last - first + 1) * cols;
        let start = (0..origin)
            .rev()
            .find(|&index| !inside(index))
            .map_or(0, |index| index + 1);
        let end = (origin + 1..limit)
            .find(|&index| !inside(index))
            .unwrap_or(limit)
            - 1;
        inside(origin).then_some(Span {
            start: Point {
                line: first + start / cols,
                column: start % cols,
            },
            end: Point {
                line: first + end / cols,
                column: end % cols,
            },
        })
    }

    #[must_use]
    pub fn line_at(&self, point: Point) -> Span {
        let (first, last) = self.logical(point.line);
        Span {
            start: Point {
                line: first,
                column: 0,
            },
            end: Point {
                line: last,
                column: self.cols() - 1,
            },
        }
    }

    #[must_use]
    pub fn target_at(&self, point: Point) -> Option<Target> {
        self.link_at(point).map(|(target, _)| target)
    }

    #[must_use]
    pub fn link_at(&self, point: Point) -> Option<(Target, Span)> {
        let line = point.line.min(self.grid.total() - 1);
        let row = self.grid.absolute(line);
        let column = point.column.min(self.cols() - 1);
        let column = column - usize::from(column > 0 && row.cells()[column].is_spacer());
        let id = self.style(row.cells()[column].style()).link;
        if let Some(link) = self.link(id) {
            return SCHEMES
                .iter()
                .any(|scheme| {
                    link.get(..scheme.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
                })
                .then(|| {
                    self.run_at(Point { line, column }, |cell| {
                        self.style(cell.style()).link == id
                    })
                })
                .flatten()
                .map(|span| (Target::Url(link.to_owned()), span));
        }
        let (first, last) = self.logical(line);
        let mut bytes = Vec::new();
        let mut offset = usize::MAX;
        for index in first..=last {
            let row = self.grid.absolute(index);
            let pointed = index == line && column < row.occupied();
            let split = if pointed { column } else { row.occupied() };
            push_cells(&mut bytes, row, 0..split);
            if pointed {
                offset = bytes.len();
            }
            push_cells(&mut bytes, row, split..row.occupied());
        }
        if let Some(range) = url_at(&bytes, offset) {
            let origin = Point {
                line: first,
                column: 0,
            };
            return Some((
                Target::Url(String::from_utf8_lossy(&bytes[range.clone()]).into_owned()),
                Span {
                    start: self.reach(origin, range.start),
                    end: self.reach(origin, range.end - 1),
                },
            ));
        }
        self.word_at(Point { line, column }).and_then(|span| {
            let path = path_candidate(&self.text(span)).to_owned();
            (!path.is_empty()).then(|| {
                let end = self.reach(span.start, path.len() - 1);
                (
                    Target::Path(path),
                    Span {
                        start: span.start,
                        end,
                    },
                )
            })
        })
    }

    fn reach(&self, start: Point, offset: usize) -> Point {
        let (_, last) = self.logical(start.line);
        let walked = (start.line..=last)
            .flat_map(|line| {
                let row = self.grid.absolute(line);
                let from = if line == start.line { start.column } else { 0 };
                (from..row.occupied())
                    .filter(move |&column| !row.cells()[column].is_spacer())
                    .map(move |column| (line, column))
            })
            .try_fold(offset, |remaining, (line, column)| {
                let width = width_at(self.grid.absolute(line), column);
                if remaining < width {
                    ControlFlow::Break(Point { line, column })
                } else {
                    ControlFlow::Continue(remaining - width)
                }
            });
        match walked {
            ControlFlow::Break(point) => point,
            ControlFlow::Continue(_) => Point {
                line: last,
                column: self.grid.absolute(last).occupied().saturating_sub(1),
            },
        }
    }
}
