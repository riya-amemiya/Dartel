use std::borrow::Cow;

use super::block::Look;
use crate::cell::Cell;
use crate::find::push_cells;
use crate::graphics::Tile;
use crate::placeholder::PLACEHOLDER;
use crate::row::{Extras, FAILED, INPUT, Logical, OUTPUT, PROMPT, Row, Started, WRAPPED};
use crate::style::StyleId;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Kept<'a> {
    pub(super) text: &'a [u8],
    pub(super) look: &'a Look,
    pub(super) row: usize,
}

#[derive(Clone, Copy, Debug)]
enum Held<'a> {
    Live(&'a Row),
    Kept(Kept<'a>),
}

#[derive(Clone, Copy, Debug)]
pub struct Line<'a>(Held<'a>);

impl<'a> Kept<'a> {
    fn marks(self) -> &'a [(u16, char)] {
        self.extras().map_or(&[], |extras| &extras.marks)
    }

    fn text(self) -> &'a [u8] {
        &self.text[self.look.span(self.row)]
    }

    fn shown(self) -> &'a [u8] {
        let text = self.text();
        text.strip_suffix(b"\n").unwrap_or(text)
    }

    fn push_shown(self, bytes: &mut Vec<u8>) {
        bytes.extend_from_slice(self.shown());
    }

    pub(super) fn extras(self) -> Option<&'a Extras> {
        self.look.extras(self.row)
    }

    pub(super) fn occupied(self) -> usize {
        usize::from(self.look.entries[self.row].occupied)
    }

    pub(super) fn flags(self) -> u8 {
        self.look.entries[self.row].flags()
    }

    pub(super) fn epoch(self) -> u32 {
        self.look.entries[self.row].epoch
    }

    pub(super) fn fits(self, cols: usize) -> bool {
        usize::from(self.look.entries[self.row].width()) <= cols
    }

    fn decode(self, cells: &mut Vec<Cell>) {
        let text = self.shown();
        if self.look.is_plain(self.row) && text.is_ascii() {
            cells.extend(text.iter().map(|&byte| Cell::ascii(byte, StyleId::DEFAULT)));
            return;
        }
        let spacers = self.look.spacers(self.row);
        if spacers.is_empty() && text.len() == self.occupied() && text.is_ascii() {
            let mut rest = text;
            for run in self.look.runs(self.row) {
                let (part, left) = rest.split_at(run.count.min(rest.len()));
                rest = left;
                if run.blank {
                    cells.resize(cells.len() + run.count, Cell::blank(run.style));
                } else {
                    cells.extend(part.iter().map(|&byte| Cell::ascii(byte, run.style)));
                }
            }
            return;
        }
        let base = cells.len();
        let is_spacer = |column: usize| {
            spacers
                .get(column / 32)
                .is_some_and(|word| word >> (column % 32) & 1 != 0)
        };
        let mut chars = str::from_utf8(text).unwrap_or_default().chars();
        let mut marks = self.marks().iter().peekable();
        let mut end = base;
        for run in self.look.runs(self.row) {
            end += run.count;
            if run.blank {
                chars.by_ref().take(run.count).for_each(drop);
                cells.resize(end, Cell::blank(run.style));
                continue;
            }
            while cells.len() < end {
                let column = cells.len() - base;
                if is_spacer(column) {
                    cells.push(Cell::spacer(run.style));
                    continue;
                }
                let Some(c) = chars.next() else {
                    break;
                };
                let wide = is_spacer(column + 1);
                let mut cell = if wide {
                    Cell::wide(c, run.style)
                } else {
                    Cell::narrow(c, run.style)
                };
                while marks
                    .next_if(|&&(at, _)| usize::from(at) == column)
                    .is_some()
                {
                    if c != PLACEHOLDER {
                        chars.next();
                        cell.mark();
                    }
                }
                cells.push(cell);
                if wide {
                    cells.push(Cell::spacer(run.style));
                }
            }
        }
    }

    pub(super) fn unload(self, logical: &mut Logical) {
        let base = logical.cells.len();
        self.decode(&mut logical.cells);
        logical.cells.truncate(base + self.occupied());
        logical.join(
            base,
            self.occupied(),
            self.flags(),
            self.epoch(),
            self.extras().cloned(),
        );
    }

    fn row(self) -> Row {
        let mut cells = Vec::with_capacity(self.occupied());
        self.decode(&mut cells);
        Row::assemble(
            cells,
            self.extras().cloned().map(Box::new),
            self.epoch(),
            self.flags(),
        )
    }
}

impl<'a> From<&'a Row> for Line<'a> {
    #[inline]
    fn from(row: &'a Row) -> Line<'a> {
        Line(Held::Live(row))
    }
}

impl<'a> From<Kept<'a>> for Line<'a> {
    #[inline]
    fn from(kept: Kept<'a>) -> Line<'a> {
        Line(Held::Kept(kept))
    }
}

impl<'a> Line<'a> {
    #[must_use]
    pub fn row(self) -> Cow<'a, Row> {
        match self.0 {
            Held::Live(row) => Cow::Borrowed(row),
            Held::Kept(kept) => Cow::Owned(kept.row()),
        }
    }

    #[inline]
    fn flags(self) -> u8 {
        match self.0 {
            Held::Live(row) => row.flags(),
            Held::Kept(kept) => kept.flags(),
        }
    }

    fn extras(self) -> Option<&'a Extras> {
        match self.0 {
            Held::Live(row) => row.extras(),
            Held::Kept(kept) => kept.extras(),
        }
    }

    fn started(self) -> Option<&'a Started> {
        self.extras().and_then(|extras| extras.command.as_ref())
    }

    #[inline]
    #[must_use]
    pub fn is_wrapped(self) -> bool {
        self.flags() & WRAPPED != 0
    }

    #[inline]
    #[must_use]
    pub fn is_prompt(self) -> bool {
        self.flags() & PROMPT != 0
    }

    #[inline]
    #[must_use]
    pub fn is_output(self) -> bool {
        self.flags() & OUTPUT != 0
    }

    #[inline]
    #[must_use]
    pub fn is_failed(self) -> bool {
        self.flags() & FAILED != 0
    }

    #[inline]
    pub(crate) fn is_input(self) -> bool {
        self.flags() & INPUT != 0
    }

    #[inline]
    pub(crate) fn tags(self) -> u8 {
        self.flags() & !WRAPPED
    }

    #[inline]
    pub(crate) fn epoch(self) -> u32 {
        match self.0 {
            Held::Live(row) => row.epoch(),
            Held::Kept(kept) => kept.epoch(),
        }
    }

    #[must_use]
    pub fn occupied(self) -> usize {
        match self.0 {
            Held::Live(row) => row.occupied(),
            Held::Kept(kept) => kept.occupied(),
        }
    }

    #[must_use]
    pub fn tiles(self) -> &'a [Tile] {
        self.extras().map_or(&[], |extras| &extras.tiles)
    }

    #[must_use]
    pub fn command(self) -> Option<&'a str> {
        self.started().and_then(|command| command.line.as_deref())
    }

    pub(crate) fn command_number(self) -> Option<u64> {
        self.started().map(|command| command.number)
    }

    pub(crate) fn push_shown(self, bytes: &mut Vec<u8>) {
        match self.0 {
            Held::Live(row) => {
                push_cells(bytes, row.cells(), row.mark_entries(), 0..row.occupied());
            }
            Held::Kept(kept) => kept.push_shown(bytes),
        }
    }

    pub(crate) fn push_text(self, bytes: &mut Vec<u8>) {
        self.push_shown(bytes);
        if !self.is_wrapped() {
            bytes.push(b'\n');
        }
    }
}
