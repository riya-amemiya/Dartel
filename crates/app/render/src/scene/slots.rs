use std::ops::Range;

use dartel_term::{Attrs, Rgb, Selection, Term};

use super::frame::{column_of, stream};
use super::paint::solid;
use super::{Scene, Sheet, Slot};
use crate::gpu::{MASK, QUAD_SIZE, Quad, append, encode};

const BACKGROUND_ROOM: usize = 2;
const GLYPH_ROOM: usize = 16;
const GAP: usize = 4096;

fn merge(writes: &mut Vec<Range<usize>>, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    match writes.last_mut() {
        Some(last) if range.start <= last.end + GAP => last.end = last.end.max(range.end),
        _ => writes.push(range),
    }
}

fn shown(selection: Selection, first: usize, lines: usize) -> Range<usize> {
    let (Selection::Stream(span) | Selection::Block(span)) = selection;
    span.start.line.saturating_sub(first).min(lines)
        ..(span.end.line + 1).saturating_sub(first).min(lines)
}

fn bytes_of(range: &Range<usize>) -> Range<usize> {
    range.start * QUAD_SIZE..range.end * QUAD_SIZE
}

impl Sheet {
    pub(super) fn mark(&mut self, range: Range<usize>) {
        merge(&mut self.writes, range);
    }
}

impl Scene {
    pub(super) fn write_rows(&mut self, term: &Term, selection: Option<Selection>) {
        let lines = self.sheet.rows.len();
        let inked = match (self.ink, selection) {
            (Some(_), Some(selection)) => shown(
                selection,
                term.grid().history() - term.display_offset(),
                lines,
            ),
            _ => 0..0,
        };
        let sheet = &mut self.sheet;
        for index in sheet.inked.start.min(lines)..sheet.inked.end.min(lines) {
            sheet.rows[index].dirty = true;
        }
        for row in &mut sheet.rows[inked.clone()] {
            row.dirty = true;
        }
        sheet.inked = inked;
        if sheet.slots.len() != lines
            || self.quads.len() > sheet.marks.len()
            || sheet.rows.iter().all(|row| row.dirty)
            || sheet.rows.iter().zip(&sheet.slots).any(|(row, slot)| {
                row.dirty
                    && (row.backgrounds.len() > slot.backgrounds.len()
                        || row.glyphs.len() > slot.glyphs.len())
            })
        {
            self.repack(term, selection);
        } else {
            self.patch(term, selection);
        }
    }

    fn repack(&mut self, term: &Term, selection: Option<Selection>) {
        let lines = self.sheet.rows.len();
        let mut bytes = std::mem::take(&mut self.sheet.bytes);
        bytes.clear();
        self.sheet.slots.clear();
        self.sheet.slots.resize_with(lines, Slot::default);
        let mut start = 0;
        if let Some([left, top, width, height]) = self.sheet.area {
            append(
                &[solid(
                    left,
                    top,
                    width,
                    height,
                    term.palette().background,
                    u8::MAX,
                )],
                0,
                &mut bytes,
            );
            start = 1;
        }
        for (row, slot) in self.sheet.rows.iter().zip(&mut self.sheet.slots) {
            append(&row.backgrounds, BACKGROUND_ROOM, &mut bytes);
            slot.backgrounds = start..start + row.backgrounds.len() + BACKGROUND_ROOM;
            start = slot.backgrounds.end;
        }
        self.sheet.marks = start..start + lines.max(self.quads.len());
        append(
            &self.quads,
            self.sheet.marks.len() - self.quads.len(),
            &mut bytes,
        );
        start = self.sheet.marks.end;
        for index in 0..lines {
            let count = {
                let glyphs = self.glyphs_of(term, selection, index);
                append(glyphs, GLYPH_ROOM, &mut bytes);
                glyphs.len()
            };
            self.sheet.slots[index].glyphs = start..start + count + GLYPH_ROOM;
            start = self.sheet.slots[index].glyphs.end;
            self.sheet.rows[index].dirty = false;
        }
        self.sheet.tail = start;
        self.sheet.mark(0..bytes.len());
        self.sheet.bytes = bytes;
    }

    fn patch(&mut self, term: &Term, selection: Option<Selection>) {
        let mut bytes = std::mem::take(&mut self.sheet.bytes);
        for index in 0..self.sheet.rows.len() {
            let range = bytes_of(&self.sheet.slots[index].backgrounds);
            if self.sheet.rows[index].dirty
                && encode(
                    &self.sheet.rows[index].backgrounds,
                    &mut bytes[range.clone()],
                )
            {
                self.sheet.mark(range);
            }
        }
        let range = bytes_of(&self.sheet.marks);
        if encode(&self.quads, &mut bytes[range.clone()]) {
            self.sheet.mark(range);
        }
        for index in 0..self.sheet.rows.len() {
            if !self.sheet.rows[index].dirty {
                continue;
            }
            let range = bytes_of(&self.sheet.slots[index].glyphs);
            if encode(
                self.glyphs_of(term, selection, index),
                &mut bytes[range.clone()],
            ) {
                self.sheet.mark(range);
            }
            self.sheet.rows[index].dirty = false;
        }
        self.sheet.bytes = bytes;
    }

    fn glyphs_of(&mut self, term: &Term, selection: Option<Selection>, index: usize) -> &[Quad] {
        match (self.ink, selection) {
            (Some(ink), Some(selection)) if self.sheet.inked.contains(&index) => {
                self.ink_row(term, selection, ink, index);
                &self.spare
            }
            _ => &self.sheet.rows[index].glyphs,
        }
    }

    #[cold]
    fn ink_row(&mut self, term: &Term, selection: Selection, ink: Rgb, index: usize) {
        let (left, width) = (self.left(), self.fonts.metrics().width as i32);
        let line = term.grid().history() - term.display_offset() + index;
        let columns = match selection {
            Selection::Stream(span) => stream(term, span, line),
            Selection::Block(span) => term.block_columns(line, span),
        };
        let row = term.visible_row(index);
        let cells = row.cells();
        self.spare.clear();
        self.spare.extend_from_slice(&self.sheet.rows[index].glyphs);
        for quad in &mut self.spare {
            if column_of(quad.rect, left, width).is_some_and(|column| {
                columns.contains(&column)
                    && !cells
                        .get(column)
                        .is_some_and(|cell| term.style(cell.style()).attrs.contains(Attrs::HIDDEN))
            }) && !(quad.source[2] > 0 && quad.source[0] & MASK == 0)
            {
                quad.color = [ink.r, ink.g, ink.b, quad.color[3]];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dartel_term::{Point, Selection, Span};

    use super::{GAP, merge, shown};

    fn span(start: usize, end: usize) -> Span {
        Span {
            start: Point {
                line: start,
                column: 0,
            },
            end: Point {
                line: end,
                column: 0,
            },
        }
    }

    #[test]
    fn write_near_the_previous_one_joins_it() {
        let mut writes = Vec::new();
        merge(&mut writes, 0..40);
        merge(&mut writes, 40 + GAP..40 + GAP + 20);
        assert_eq!(writes, std::slice::from_ref(&(0..40 + GAP + 20)));
    }

    #[test]
    fn write_past_the_gap_stays_apart() {
        let mut writes = Vec::new();
        merge(&mut writes, 0..40);
        merge(&mut writes, 41 + GAP..61 + GAP);
        assert_eq!(writes, [0..40, 41 + GAP..61 + GAP]);
    }

    #[test]
    fn empty_write_is_dropped() {
        let mut writes = Vec::new();
        merge(&mut writes, 0..40);
        merge(&mut writes, 100..100);
        assert_eq!(writes, std::slice::from_ref(&(0..40)));
    }

    #[test]
    fn selection_covers_the_rows_of_its_visible_lines() {
        assert_eq!(shown(Selection::Stream(span(12, 14)), 10, 24), 2..5);
    }

    #[test]
    fn selection_above_the_screen_covers_no_row() {
        assert!(shown(Selection::Block(span(2, 4)), 10, 24).is_empty());
    }

    #[test]
    fn selection_past_the_screen_stops_at_the_last_row() {
        assert_eq!(shown(Selection::Stream(span(30, 40)), 10, 24), 20..24);
    }
}
