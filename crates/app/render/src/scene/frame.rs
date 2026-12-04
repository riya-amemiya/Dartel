use std::ops::Range;
use std::sync::Arc;

use dartel_term::{Attrs, CursorShape, Picture, Rgb, Selection, Span, Term};

use super::paint::{centering, look, solid, textured};
use super::{Label, Overlay, Row, Scene};
use crate::gpu::{Layer, Quad};

const MATCH_ALPHA: u8 = 90;
const LINK_ALPHA: u8 = 72;
const CURRENT_ALPHA: u8 = 170;
const SCROLL_ALPHA: u8 = 128;

fn thumb(track: i32, cell: i32, lines: usize, history: usize, first: usize) -> (i32, i32) {
    let length = ((i64::from(track) * lines as i64 / (history + lines) as i64) as i32)
        .clamp(cell.min(track), track);
    (
        (i64::from(track - length) * first as i64 / history.max(1) as i64) as i32,
        length,
    )
}

fn stream(term: &Term, span: Span, line: usize) -> Range<usize> {
    let start = if line == span.start.line {
        span.start.column
    } else {
        0
    };
    let end = if line == span.end.line {
        (span.end.column
            + 1
            + usize::from(
                term.grid()
                    .absolute(line)
                    .cells()
                    .get(span.end.column)
                    .is_some_and(|cell| cell.is_wide()),
            ))
        .min(term.cols())
    } else {
        term.cols()
    };
    start..end
}

fn column_of(rect: [i16; 4], left: i32, width: i32) -> Option<usize> {
    usize::try_from((i32::from(rect[0]) + i32::from(rect[2]) / 2 - left).div_euclid(width)).ok()
}

impl Scene {
    fn compose_pictures(&mut self) {
        let mut pictures: Vec<&(Arc<Picture>, Quad)> =
            self.rows.iter().flat_map(|row| &row.pictures).collect();
        if pictures.is_empty() {
            return;
        }
        pictures.sort_by_key(|(picture, _)| picture.serial);
        self.layers.push(Layer {
            picture: None,
            count: self.quads.len() as u32,
        });
        for (picture, quad) in pictures {
            match self.layers.last_mut() {
                Some(Layer {
                    picture: Some(last),
                    count,
                }) if Arc::ptr_eq(last, picture) => *count += 1,
                _ => self.layers.push(Layer {
                    picture: Some(Arc::clone(picture)),
                    count: 1,
                }),
            }
            self.quads.push(*quad);
        }
    }

    fn shift(&mut self, term: &Term) {
        let shift = term.damage().shift();
        if shift == 0 || self.stale || term.damage().is_full() {
            return;
        }
        self.rows.rotate_left(shift);
        let rise = (shift as u32 * self.fonts.metrics().height) as i16;
        let kept = self.rows.len() - shift;
        for row in &mut self.rows[..kept] {
            for quad in row
                .backgrounds
                .iter_mut()
                .chain(&mut row.glyphs)
                .chain(row.pictures.iter_mut().map(|(_, quad)| quad))
            {
                quad.rect[1] -= rise;
            }
        }
    }

    pub fn compose(&mut self, term: &Term, overlay: &Overlay<'_>) {
        if self.rows.len() != term.lines() {
            self.rows.clear();
            self.rows.resize_with(term.lines(), Row::default);
            self.stale = true;
        }
        self.shift(term);
        if !(self.compose_rows(term)
            && (!self.fonts.ligatures() || self.ligate_rows(term))
            && (!(self.seen.joiner || self.seen.linker) || self.unite_rows(term)))
        {
            self.forget_glyphs();
            self.rows.resize_with(term.lines(), Row::default);
            self.compose_rows(term);
            self.ligate_rows(term);
            self.unite_rows(term);
        }
        if term.has_virtual_placements() {
            self.compose_placeholders(term);
        }
        self.stale = false;
        self.quads.clear();
        self.layers.clear();
        for row in &self.rows {
            self.quads.extend_from_slice(&row.backgrounds);
        }
        match overlay.selection {
            Some(Selection::Stream(span)) => self.highlight(term, span, self.selection, u8::MAX),
            Some(Selection::Block(span)) => {
                self.highlight_block(term, span, self.selection, u8::MAX);
            }
            None => {}
        }
        let glyphs = self.quads.len();
        for row in &self.rows {
            self.quads.extend_from_slice(&row.glyphs);
        }
        if let (Some(ink), Some(selection)) = (self.ink, overlay.selection) {
            self.ink_selection(term, selection, ink, glyphs);
        }
        self.compose_pictures();
        let first = term.grid().history() - term.display_offset();
        for span in overlay.matches[overlay
            .matches
            .partition_point(|span| span.end.line < first)..]
            .iter()
            .take_while(|span| span.start.line < first + term.lines())
        {
            self.highlight(term, *span, term.palette().indexed(3), MATCH_ALPHA);
        }
        if let Some(span) = overlay.current {
            self.highlight(term, span, term.palette().indexed(3), CURRENT_ALPHA);
        }
        if let Some(span) = overlay.link {
            self.compose_link(term, span);
        }
        if let Some(text) = overlay.sticky {
            self.compose_sticky(term, text);
        }
        self.thumb = (term.display_offset() > 0).then(|| {
            let metrics = self.fonts.metrics();
            let (offset, length) = thumb(
                (term.lines() as u32 * metrics.height) as i32,
                metrics.height as i32,
                term.lines(),
                term.grid().history(),
                first,
            );
            [
                overlay.width as i32 - 2 * metrics.stroke as i32,
                self.top() + offset,
                2 * metrics.stroke as i32,
                length,
            ]
        });
        if let Some([left, top, width, height]) = self.thumb {
            self.quads.push(solid(
                left,
                top,
                width,
                height,
                term.palette().foreground,
                SCROLL_ALPHA,
            ));
        }
        if overlay.caret && overlay.preedit.is_empty() {
            self.compose_cursor(term, overlay.focused);
        }
        self.banner = None;
        if let Some(banner) = &overlay.banner {
            self.compose_banner(term, banner);
        } else if !overlay.preedit.is_empty() {
            self.label(
                term,
                &Label {
                    line: term.cursor().line.min(term.lines() - 1),
                    column: term.cursor().column,
                    text: overlay.preedit,
                    ink: term.palette().foreground,
                    paper: term.palette().background,
                    underlined: true,
                },
            );
        }
        if let Some(picker) = &overlay.picker {
            self.compose_picker(term, picker);
        }
        if self.bar {
            self.compose_tabs(term.palette(), overlay);
        } else if let Some(Some(progress)) = overlay.progress.get(overlay.active) {
            self.compose_progress(term.palette(), *progress, 0, 0, overlay.width as i32);
        }
        self.popup = None;
        if let Some(popup) = &overlay.popup {
            self.compose_popup(term.palette(), popup, overlay.width);
        }
        self.layers.push(Layer {
            picture: None,
            count: self.quads.len() as u32
                - self.layers.iter().map(|layer| layer.count).sum::<u32>(),
        });
    }

    fn highlight(&mut self, term: &Term, span: Span, color: Rgb, alpha: u8) {
        let height = self.fonts.metrics().height as i32;
        self.shade(term, span, color, alpha, [0, height]);
    }

    fn shade(&mut self, term: &Term, span: Span, color: Rgb, alpha: u8, band: [i32; 2]) {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let first = term.grid().history() - term.display_offset();
        for line in span.start.line.max(first)..=span.end.line.min(first + term.lines() - 1) {
            let columns = stream(term, span, line);
            if !columns.is_empty() {
                self.quads.push(solid(
                    self.padding + columns.start as i32 * width,
                    self.top() + (line - first) as i32 * height + band[0],
                    columns.len() as i32 * width,
                    band[1],
                    color,
                    alpha,
                ));
            }
        }
    }

    #[cold]
    fn ink_selection(&mut self, term: &Term, selection: Selection, ink: Rgb, start: usize) {
        let width = self.fonts.metrics().width as i32;
        let first = term.grid().history() - term.display_offset();
        let (Selection::Stream(span) | Selection::Block(span)) = selection;
        for (index, range) in self
            .rows
            .iter()
            .scan(start, |end, row| {
                let range = *end..*end + row.glyphs.len();
                *end = range.end;
                Some(range)
            })
            .enumerate()
        {
            let line = first + index;
            if !(span.start.line..=span.end.line).contains(&line) {
                continue;
            }
            let columns = match selection {
                Selection::Stream(span) => stream(term, span, line),
                Selection::Block(span) => term.block_columns(line, span),
            };
            let cells = term.visible_row(index).cells();
            for quad in &mut self.quads[range] {
                if column_of(quad.rect, self.padding, width).is_some_and(|column| {
                    columns.contains(&column)
                        && !cells.get(column).is_some_and(|cell| {
                            term.style(cell.style()).attrs.contains(Attrs::HIDDEN)
                        })
                }) && !(quad.source[2] > 0
                    && self.colored.contains(&[quad.source[0], quad.source[1]]))
                {
                    quad.color = [ink.r, ink.g, ink.b, quad.color[3]];
                }
            }
        }
    }

    fn compose_link(&mut self, term: &Term, span: Span) {
        let metrics = self.fonts.metrics();
        let color = term.palette().indexed(12);
        self.highlight(term, span, color, LINK_ALPHA);
        self.shade(
            term,
            span,
            color,
            u8::MAX,
            [metrics.underline, metrics.stroke as i32],
        );
    }

    fn highlight_block(&mut self, term: &Term, span: Span, color: Rgb, alpha: u8) {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let first = term.grid().history() - term.display_offset();
        for line in span.start.line.max(first)..=span.end.line.min(first + term.lines() - 1) {
            let columns = term.block_columns(line, span);
            if columns.start < columns.end {
                self.quads.push(solid(
                    self.padding + columns.start as i32 * width,
                    self.top() + (line - first) as i32 * height,
                    columns.len() as i32 * width,
                    height,
                    color,
                    alpha,
                ));
            }
        }
    }

    fn compose_cursor(&mut self, term: &Term, focused: bool) {
        let cursor = term.cursor();
        if !cursor.visible {
            return;
        }
        let metrics = self.fonts.metrics();
        let (width, height, stroke) = (
            metrics.width as i32,
            metrics.height as i32,
            metrics.stroke as i32,
        );
        let cells = term.visible_row(cursor.line).cells();
        let column = cursor.column
            - usize::from(
                cells
                    .get(cursor.column)
                    .is_some_and(|cell| cell.is_spacer()),
            );
        let Some(cell) = cells.get(column) else {
            return;
        };
        let span = if cell.is_wide() { 2 * width } else { width };
        let (x, y) = (
            self.padding + column as i32 * width,
            self.top() + cursor.line as i32 * height,
        );
        let color = term.palette().cursor;
        match (focused, cursor.shape) {
            (false, _) => {
                for (left, top, wide, tall) in [
                    (x, y, span, stroke),
                    (x, y + height - stroke, span, stroke),
                    (x, y, stroke, height),
                    (x + span - stroke, y, stroke, height),
                ] {
                    self.quads
                        .push(solid(left, top, wide, tall, color, u8::MAX));
                }
            }
            (true, CursorShape::Block) => {
                self.quads.push(solid(x, y, span, height, color, u8::MAX));
                if let Some(glyph) = cell.ch().and_then(|c| {
                    self.glyph(
                        c,
                        look(term.style(cell.style()), term.palette(), false).face,
                    )
                }) && glyph.size[0] > 0
                {
                    self.quads.push(textured(
                        x + centering(span, glyph) + i32::from(glyph.left),
                        y + metrics.ascent - i32::from(glyph.top),
                        glyph,
                        term.palette().background,
                    ));
                }
            }
            (true, CursorShape::Underline) => self.quads.push(solid(
                x,
                y + height - 2 * stroke,
                span,
                2 * stroke,
                color,
                u8::MAX,
            )),
            (true, CursorShape::Bar) => {
                self.quads
                    .push(solid(x, y, 2 * stroke, height, color, u8::MAX));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{column_of, thumb};

    #[test]
    fn glyph_belongs_to_the_column_of_its_center() {
        assert_eq!(column_of([38, 0, 6, 14], 8, 10), Some(3));
    }

    #[test]
    fn glyph_that_reaches_into_the_column_before_stays_in_its_own() {
        assert_eq!(column_of([36, 0, 9, 14], 8, 10), Some(3));
    }

    #[test]
    fn wide_glyph_belongs_to_its_second_column() {
        assert_eq!(column_of([10, 0, 18, 14], 8, 10), Some(1));
    }

    #[test]
    fn underline_of_a_cell_belongs_to_that_cell() {
        assert_eq!(column_of([18, 12, 10, 1], 8, 10), Some(1));
    }

    #[test]
    fn glyph_left_of_the_padding_has_no_column() {
        assert_eq!(column_of([0, 0, 4, 14], 8, 10), None);
    }

    #[test]
    fn thumb_starts_at_the_top_on_the_oldest_row() {
        assert_eq!(thumb(240, 10, 24, 76, 0), (0, 57));
    }

    #[test]
    fn thumb_moves_down_with_the_first_visible_row() {
        assert_eq!(thumb(240, 10, 24, 76, 38), (91, 57));
    }

    #[test]
    fn thumb_touches_the_bottom_on_the_newest_row() {
        assert_eq!(thumb(240, 10, 24, 76, 76), (183, 57));
    }

    #[test]
    fn thumb_is_at_least_one_cell_long() {
        assert_eq!(thumb(240, 10, 24, 100_000, 50_000), (115, 10));
    }

    #[test]
    fn thumb_fills_the_track_without_history() {
        assert_eq!(thumb(240, 10, 24, 0, 0), (0, 240));
    }
}
