use std::ops::Range;

use dartel_term::{CursorShape, Palette, Rgb, Selection, Span, Term};

use super::paint::{centering, look, solid, textured, tint};
use super::{Chrome, Field, Label, Overlay, Row, Scene, Sheet, Tiled};
use crate::gpu::{Layer, Portrait, QUAD_SIZE, Quad, append, encode, stack};

const MATCH_ALPHA: u8 = 90;
const LINK_ALPHA: u8 = 72;
const CURRENT_ALPHA: u8 = 170;
const SCROLL_ALPHA: u8 = 128;
const UNDER_FILLS: i32 = i32::MIN / 2;

fn thumb(track: i32, cell: i32, lines: usize, history: usize, above: i64) -> (i32, i32) {
    let length = ((i64::from(track) * lines as i64 / (history + lines) as i64) as i32)
        .clamp(cell.min(track), track);
    (
        (i64::from(track - length) * above / (history.max(1) as i64 * i64::from(cell))) as i32,
        length,
    )
}

fn row_of(offset: i32, travel: i32, history: usize) -> Option<usize> {
    let (offset, travel) = (i64::from(offset.clamp(0, travel)), i64::from(travel));
    (travel > 0).then(|| ((2 * offset * history as i64 + travel) / (2 * travel)) as usize)
}

pub(super) fn grasped(
    [left, top, width, height]: [i32; 4],
    reach: i32,
    x: i32,
    y: i32,
) -> Option<i32> {
    let right = left + width;
    ((right - reach.max(width)..right).contains(&x) && (top..top + height).contains(&y))
        .then_some(y - top)
}

pub(super) fn stream(term: &Term, span: Span, line: usize) -> Range<usize> {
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

pub(super) fn column_of(rect: [i16; 4], left: i32, width: i32) -> Option<usize> {
    usize::try_from((i32::from(rect[0]) + i32::from(rect[2]) / 2 - left).div_euclid(width)).ok()
}

fn arrange(
    mut pictures: Vec<&Tiled>,
    [ground, marks, tail]: [usize; 3],
    quads: &mut Vec<Quad>,
    layers: &mut Vec<Layer>,
) {
    pictures.sort_by_key(|tiled| (tiled.depth, tiled.image, tiled.picture.serial));
    let (fills, text) = (
        pictures.partition_point(|tiled| tiled.depth < UNDER_FILLS),
        pictures.partition_point(|tiled| tiled.depth < 0),
    );
    stack(layers, None, 0..ground);
    for (range, above) in [
        (0..fills, ground..marks),
        (fills..text, marks..tail),
        (text..pictures.len(), 0..0),
    ] {
        for tiled in &pictures[range] {
            let at = tail + quads.len();
            stack(layers, Some(&tiled.picture), at..at + 1);
            quads.push(tiled.quad);
        }
        stack(layers, None, above);
    }
}

fn shared(one: [i32; 4], other: [i32; 4]) -> Option<[i32; 4]> {
    let (left, top) = (one[0].max(other[0]), one[1].max(other[1]));
    let width = (one[0] + one[2]).min(other[0] + other[2]) - left;
    let height = (one[1] + one[3]).min(other[1] + other[3]) - top;
    (width > 0 && height > 0).then_some([left, top, width, height])
}

impl Sheet {
    fn finish(&mut self, quads: &[Quad], overlays: usize) {
        stack(&mut self.layers, None, overlays..self.tail + quads.len());
        let start = self.tail * QUAD_SIZE;
        let end = start + quads.len() * QUAD_SIZE;
        if self.bytes.len() == end {
            if encode(quads, &mut self.bytes[start..]) {
                self.mark(start..end);
            }
        } else {
            self.bytes.truncate(start);
            append(quads, 0, &mut self.bytes);
            self.mark(start..end);
        }
    }
}

impl Scene {
    fn compose_pictures(&mut self) {
        arrange(
            self.sheet
                .rows
                .iter()
                .flat_map(|row| &row.pictures)
                .chain(&self.sheet.relatives)
                .collect(),
            [
                usize::from(self.sheet.area.is_some()),
                self.sheet.marks.start,
                self.sheet.tail,
            ],
            &mut self.quads,
            &mut self.sheet.layers,
        );
    }

    fn shift(&mut self, term: &Term) {
        let (shift, slide) = (term.damage().shift(), term.slide() as i32);
        let rise = (shift as i32 * self.fonts.metrics().height as i32 + slide
            - std::mem::replace(&mut self.sheet.slide, slide)) as i16;
        if rise == 0 || self.sheet.stale || term.damage().is_full() {
            return;
        }
        self.sheet.rows.rotate_left(shift);
        self.sheet.slots.clear();
        let kept = self.sheet.rows.len() - shift;
        for row in &mut self.sheet.rows[..kept] {
            for quad in row
                .backgrounds
                .iter_mut()
                .chain(&mut row.glyphs)
                .chain(row.pictures.iter_mut().map(|tiled| &mut tiled.quad))
            {
                quad.rect[1] -= rise;
            }
        }
    }

    pub fn compose(&mut self, index: usize, term: &Term, overlay: &Overlay<'_>) {
        self.turn(index);
        if self.atlas.generation() != self.generation {
            self.forget_glyphs();
        }
        let lines = term.visible_lines();
        if self.sheet.rows.len() != lines {
            self.sheet.rows.clear();
            self.sheet.rows.resize_with(lines, Row::default);
            self.sheet.stale = true;
        }
        self.shift(term);
        if !(self.compose_rows(term)
            && (!self.fonts.ligatures() || self.ligate_rows(term))
            && (!(self.seen.joiner || self.seen.linker) || self.unite_rows(term)))
        {
            self.atlas.clear();
            self.forget_glyphs();
            self.sheet.rows.resize_with(lines, Row::default);
            self.compose_rows(term);
            self.ligate_rows(term);
            self.unite_rows(term);
        }
        if term.has_virtual_placements() {
            self.compose_placeholders(term);
        }
        self.sheet.relatives.clear();
        if term.has_relative_placements() {
            self.compose_relatives(term);
        }
        self.sheet.stale = false;
        self.quads.clear();
        self.sheet.layers.clear();
        self.sheet.writes.clear();
        match overlay.selection {
            Some(Selection::Stream(span)) => self.highlight(term, span, self.selection, u8::MAX),
            Some(Selection::Block(span)) => {
                self.highlight_block(term, span, self.selection, u8::MAX);
            }
            None => {}
        }
        self.write_rows(term, overlay.selection);
        self.quads.clear();
        self.compose_pictures();
        let overlays = self.sheet.tail + self.quads.len();
        let first = term.grid().history() - term.display_offset();
        for span in overlay.matches[overlay
            .matches
            .partition_point(|span| span.end.line < first)..]
            .iter()
            .take_while(|span| span.start.line < first + lines)
        {
            self.highlight(term, *span, term.palette().indexed(3), MATCH_ALPHA);
        }
        if let Some(span) = overlay.current {
            self.highlight(term, span, term.palette().indexed(3), CURRENT_ALPHA);
        }
        if let Some(span) = overlay.link {
            self.compose_link(term, span);
        }
        if overlay.caret && overlay.preedit.is_empty() {
            self.compose_cursor(term, overlay.focused);
        }
        if self.sheet.slide > 0 {
            self.cover_margins(term);
        }
        if let Some(text) = overlay.sticky {
            self.compose_sticky(term, text);
        }
        self.sheet.thumb = (term.display_offset() > 0).then(|| {
            let metrics = self.fonts.metrics();
            let right = self
                .sheet
                .area
                .map_or(self.size[0] as i32, |[left, _, width, _]| left + width);
            let (offset, length) = thumb(
                (term.lines() as u32 * metrics.height) as i32,
                metrics.height as i32,
                term.lines(),
                term.grid().history(),
                first as i64 * i64::from(metrics.height) + i64::from(self.sheet.slide),
            );
            [
                right - 2 * metrics.stroke as i32,
                self.top() + offset,
                2 * metrics.stroke as i32,
                length,
            ]
        });
        if let Some([left, top, width, height]) = self.sheet.thumb {
            self.quads.push(solid(
                left,
                top,
                width,
                height,
                term.palette().foreground,
                SCROLL_ALPHA,
            ));
        }
        self.sheet.banner = None;
        if let Some(banner) = &overlay.banner {
            self.compose_banner(term, banner);
        } else if !overlay.preedit.is_empty() {
            self.label(
                Field {
                    top: self.row_top(0),
                    ..self.pane(term)
                },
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
        if let Some(chrome) = &overlay.chrome {
            self.compose_chrome(term.palette(), chrome);
        }
        self.sheet.finish(&self.quads, overlays);
    }

    fn cover_margins(&mut self, term: &Term) {
        let [left, top, width, height] =
            self.sheet
                .area
                .unwrap_or([0, 0, self.size[0] as i32, self.size[1] as i32]);
        let (first, end) = (
            self.top(),
            self.top() + term.lines() as i32 * self.fonts.metrics().height as i32,
        );
        for (from, to) in [(top, first), (end, top + height)] {
            self.quads.push(solid(
                left,
                from,
                width,
                (to - from).max(0),
                term.palette().background,
                u8::MAX,
            ));
        }
    }

    fn compose_chrome(&mut self, palette: &Palette, chrome: &Chrome<'_>) {
        if let Some(picker) = &chrome.picker {
            self.compose_picker(palette, picker);
        }
        let width = self.size[0];
        if self.bar {
            self.compose_tabs(palette, chrome, width);
        } else {
            self.compose_lone_tab(palette, chrome, width as i32);
        }
        self.popup = None;
        if let Some(popup) = &chrome.popup {
            self.compose_popup(palette, popup);
        }
    }

    #[must_use]
    pub fn thumb_row(&self, index: usize, top: i32, lines: usize, history: usize) -> Option<usize> {
        let cell = self.fonts.metrics().height as i32;
        let track = lines as i32 * cell;
        row_of(
            top - self.origin(self.sheet(index))[1],
            track - thumb(track, cell, lines, history, 0).1,
            history,
        )
    }

    pub fn compose_frame(&mut self, palette: &Palette, chrome: &Chrome<'_>, focus: usize) {
        let half = self.fonts.metrics().stroke as i32;
        let color = tint(palette.background, palette.foreground);
        let near = self.sheet(focus).area.map(|[left, top, width, height]| {
            [left - half, top - half, width + 2 * half, height + 2 * half]
        });
        self.quads.clear();
        for [left, top, width, height] in &self.borders {
            self.quads
                .push(solid(*left, *top, *width, *height, color, u8::MAX));
        }
        self.quads.extend(
            self.borders
                .iter()
                .filter_map(|border| shared(*border, near?))
                .map(|[left, top, width, height]| {
                    solid(left, top, width, height, palette.cursor, u8::MAX)
                }),
        );
        self.compose_chrome(palette, chrome);
        self.frame.layers.clear();
        self.frame.writes.clear();
        self.frame.finish(&self.quads, 0);
    }

    #[cold]
    pub fn portray(
        &mut self,
        term: &Term,
        focused: bool,
        selection: Option<Selection>,
    ) -> Portrait {
        let bar = std::mem::take(&mut self.bar);
        let size = self.window_size(term.cols(), term.lines());
        let kept = (
            std::mem::take(&mut self.sheet),
            std::mem::replace(&mut self.size, size),
        );
        let generation = self.generation;
        self.compose(
            self.at,
            term,
            &Overlay {
                focused,
                caret: true,
                preedit: "",
                selection,
                matches: &[],
                current: None,
                link: None,
                banner: None,
                sticky: None,
                chrome: None,
            },
        );
        let drawn = std::mem::replace(&mut self.sheet, kept.0);
        (self.bar, self.size) = (bar, kept.1);
        if self.generation != generation {
            self.sheet.forget();
        }
        Portrait {
            bytes: drawn.bytes,
            layers: drawn.layers,
            size,
        }
    }

    fn highlight(&mut self, term: &Term, span: Span, color: Rgb, alpha: u8) {
        let height = self.fonts.metrics().height as i32;
        self.shade(term, span, color, alpha, [0, height]);
    }

    fn shade(&mut self, term: &Term, span: Span, color: Rgb, alpha: u8, band: [i32; 2]) {
        let width = self.fonts.metrics().width as i32;
        let first = term.grid().history() - term.display_offset();
        let last = first + term.visible_lines() - 1;
        for line in span.start.line.max(first)..=span.end.line.min(last) {
            let columns = stream(term, span, line);
            if !columns.is_empty() {
                self.quads.push(solid(
                    self.left() + columns.start as i32 * width,
                    self.row_top(line - first) + band[0],
                    columns.len() as i32 * width,
                    band[1],
                    color,
                    alpha,
                ));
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
        let last = first + term.visible_lines() - 1;
        for line in span.start.line.max(first)..=span.end.line.min(last) {
            let columns = term.block_columns(line, span);
            if columns.start < columns.end {
                self.quads.push(solid(
                    self.left() + columns.start as i32 * width,
                    self.row_top(line - first),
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
            self.left() + column as i32 * width,
            self.row_top(cursor.line),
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
    use std::ops::Range;
    use std::sync::Arc;

    use dartel_term::Picture;

    use super::{Tiled, UNDER_FILLS, arrange, column_of, grasped, row_of, shared, thumb};
    use crate::gpu::Quad;

    fn tiled(serial: u64, depth: i32, image: u32) -> Tiled {
        Tiled {
            picture: Arc::new(Picture {
                serial,
                width: 1,
                height: 1,
                pixels: vec![0; 4],
            }),
            quad: Quad::default(),
            depth,
            image,
        }
    }

    fn layered(ground: usize, pictures: &[&Tiled]) -> Vec<(Option<u64>, Range<u32>)> {
        let mut layers = Vec::new();
        arrange(
            pictures.to_vec(),
            [ground, 10, 30],
            &mut Vec::new(),
            &mut layers,
        );
        layers
            .into_iter()
            .map(|layer| (layer.picture.map(|picture| picture.serial), layer.quads))
            .collect()
    }

    fn drawn(pictures: &[&Tiled]) -> Vec<(Option<u64>, Range<u32>)> {
        layered(0, pictures)
    }

    #[test]
    fn picture_under_the_cell_colors_lies_above_the_ground_of_its_pane() {
        assert_eq!(
            layered(1, &[&tiled(1, UNDER_FILLS - 1, 0)]),
            [(None, 0..1), (Some(1), 30..31), (None, 1..30)]
        );
    }

    #[test]
    fn pane_without_pictures_is_one_layer() {
        assert_eq!(layered(1, &[]), [(None, 0..30)]);
    }

    #[test]
    fn frame_without_pictures_is_one_layer() {
        assert_eq!(drawn(&[]), [(None, 0..30)]);
    }

    #[test]
    fn picture_with_a_negative_depth_lies_between_the_cell_colors_and_the_text() {
        assert_eq!(
            drawn(&[&tiled(1, -1, 0)]),
            [(None, 0..10), (Some(1), 30..31), (None, 10..30)]
        );
    }

    #[test]
    fn picture_below_half_of_the_smallest_depth_lies_under_the_cell_colors() {
        assert_eq!(
            drawn(&[&tiled(1, UNDER_FILLS - 1, 0)]),
            [(Some(1), 30..31), (None, 0..30)]
        );
    }

    #[test]
    fn picture_at_half_of_the_smallest_depth_lies_above_the_cell_colors() {
        assert_eq!(
            drawn(&[&tiled(1, UNDER_FILLS, 0)]),
            [(None, 0..10), (Some(1), 30..31), (None, 10..30)]
        );
    }

    #[test]
    fn picture_at_depth_zero_lies_above_the_text() {
        assert_eq!(
            drawn(&[&tiled(1, 0, 0)]),
            [(None, 0..30), (Some(1), 30..31)]
        );
    }

    #[test]
    fn pictures_are_ordered_by_depth_before_image_and_serial_number() {
        assert_eq!(
            drawn(&[
                &tiled(1, 2, 1),
                &tiled(2, 1, 9),
                &tiled(3, 1, 5),
                &tiled(4, 1, 5)
            ]),
            [
                (None, 0..30),
                (Some(3), 30..31),
                (Some(4), 31..32),
                (Some(2), 32..33),
                (Some(1), 33..34)
            ]
        );
    }

    #[test]
    fn tiles_of_one_picture_share_a_layer() {
        let first = tiled(1, 0, 0);
        let second = Tiled {
            picture: Arc::clone(&first.picture),
            ..tiled(1, 0, 0)
        };
        assert_eq!(
            drawn(&[&first, &second]),
            [(None, 0..30), (Some(1), 30..32)]
        );
    }

    #[test]
    fn border_beside_the_focused_pane_shares_the_half_next_to_it() {
        assert_eq!(
            shared([100, 0, 4, 60], [-2, -2, 104, 64]),
            Some([100, 0, 2, 60])
        );
    }

    #[test]
    fn border_away_from_the_focused_pane_shares_nothing() {
        assert_eq!(shared([200, 0, 4, 60], [-2, -2, 104, 64]), None);
    }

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
        assert_eq!(thumb(240, 10, 24, 76, 380), (91, 57));
    }

    #[test]
    fn thumb_moves_with_the_pixels_of_a_cut_row() {
        assert_eq!(thumb(240, 10, 24, 76, 385), (92, 57));
    }

    #[test]
    fn thumb_touches_the_bottom_on_the_newest_row() {
        assert_eq!(thumb(240, 10, 24, 76, 760), (183, 57));
    }

    #[test]
    fn thumb_is_at_least_one_cell_long() {
        assert_eq!(thumb(240, 10, 24, 100_000, 500_000), (115, 10));
    }

    #[test]
    fn thumb_fills_the_track_without_history() {
        assert_eq!(thumb(240, 10, 24, 0, 0), (0, 240));
    }

    #[test]
    fn dragged_thumb_shows_the_oldest_row_at_the_top_and_the_newest_at_the_bottom() {
        assert_eq!(row_of(0, 230, 100_000), Some(0));
        assert_eq!(row_of(230, 230, 100_000), Some(100_000));
    }

    #[test]
    fn dragged_thumb_past_an_end_of_the_track_stays_at_that_end() {
        assert_eq!(row_of(-40, 230, 100_000), Some(0));
        assert_eq!(row_of(400, 230, 100_000), Some(100_000));
    }

    #[test]
    fn dragged_thumb_shows_the_row_whose_place_is_nearest() {
        assert_eq!(row_of(91, 183, 76), Some(38));
        assert_eq!(row_of(1, 183, 76), Some(0));
        assert_eq!(row_of(2, 183, 76), Some(1));
    }

    #[test]
    fn thumb_that_fills_the_track_cannot_be_dragged() {
        assert_eq!(row_of(0, 0, 76), None);
    }

    #[test]
    fn thumb_is_grasped_from_the_padding_beside_it() {
        assert_eq!(grasped([796, 100, 4, 50], 16, 784, 110), Some(10));
        assert_eq!(grasped([796, 100, 4, 50], 16, 783, 110), None);
        assert_eq!(grasped([796, 100, 4, 50], 16, 800, 110), None);
    }

    #[test]
    fn thumb_is_grasped_on_its_own_width_without_padding() {
        assert_eq!(grasped([796, 100, 4, 50], 0, 796, 100), Some(0));
        assert_eq!(grasped([796, 100, 4, 50], 0, 795, 100), None);
    }

    #[test]
    fn track_above_and_below_the_thumb_is_not_grasped() {
        assert_eq!(grasped([796, 100, 4, 50], 16, 798, 99), None);
        assert_eq!(grasped([796, 100, 4, 50], 16, 798, 150), None);
    }
}
