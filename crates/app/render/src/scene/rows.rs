use std::sync::Arc;

use dartel_term::{Attrs, Modes, Rgb, Term, Tile};

use super::glyphs::pattern_of;
use super::paint::{centering, look, pictured, solid, textured};
use super::{Scene, Tiled};

impl Scene {
    fn tiled(&self, tile: &Tile, line: usize) -> Tiled {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        Tiled {
            picture: Arc::clone(&tile.picture),
            quad: pictured(
                tile,
                [
                    self.left() + i32::from(tile.column) * width,
                    self.top() + line as i32 * height,
                ],
                [width, height],
            ),
            depth: tile.depth,
            image: tile.image,
        }
    }

    #[cold]
    pub(super) fn compose_placeholders(&mut self, term: &Term) {
        for line in 0..term.lines() {
            if !(self.sheet.stale || term.damage().line(line)) {
                continue;
            }
            let mut pictures = std::mem::take(&mut self.sheet.rows[line].pictures);
            pictures.extend(
                term.placeholder_tiles(line)
                    .iter()
                    .map(|tile| self.tiled(tile, line)),
            );
            self.sheet.rows[line].pictures = pictures;
        }
    }

    #[cold]
    pub(super) fn compose_relatives(&mut self, term: &Term) {
        self.sheet.relatives = term
            .relative_tiles()
            .iter()
            .map(|(line, tile)| self.tiled(tile, *line))
            .collect();
    }

    pub(super) fn compose_rows(&mut self, term: &Term) -> bool {
        (0..term.lines()).all(|line| {
            !(self.sheet.stale || term.damage().line(line)) || self.compose_row(term, line)
        })
    }

    fn compose_row(&mut self, term: &Term, line: usize) -> bool {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let top = self.top() + line as i32 * height;
        let reverse = term.modes().contains(Modes::REVERSE_VIDEO);
        let source = term.visible_row(line);
        let mut row = std::mem::take(&mut self.sheet.rows[line]);
        let padding = self.left();
        row.backgrounds.clear();
        row.glyphs.clear();
        row.pictures.clear();
        row.pictures
            .extend(source.tiles().iter().map(|tile| self.tiled(tile, line)));
        let strip = |start: usize, end: usize, color: Rgb| {
            solid(
                padding + start as i32 * width,
                top,
                (end - start) as i32 * width,
                height,
                color,
                u8::MAX,
            )
        };
        let cells = &source.cells()[..source.used().min(term.cols())];
        let last = cells
            .last()
            .copied()
            .filter(|_| cells.len() == term.cols())
            .unwrap_or_default();
        let tail = look(term.style(last.style()), term.palette(), reverse);
        let body = if last.is_blank()
            && !tail.attrs.contains(Attrs::ANY_UNDERLINE)
            && !tail.attrs.contains(Attrs::STRIKETHROUGH)
        {
            cells
                .iter()
                .rposition(|cell| *cell != last)
                .map_or(0, |index| index + 1)
        } else {
            cells.len()
        };
        let mut current = (last.style(), tail);
        let mut fill: Option<(usize, Rgb)> = None;
        let mut complete = true;
        'cells: for (column, cell) in cells[..body].iter().enumerate() {
            if cell.style() != current.0 {
                current = (
                    cell.style(),
                    look(term.style(cell.style()), term.palette(), reverse),
                );
            }
            let look = current.1;
            let left = padding + column as i32 * width;
            if fill.map(|(_, color)| color) != look.background {
                if let Some((start, color)) = fill {
                    row.backgrounds.push(strip(start, column, color));
                }
                fill = look.background.map(|color| (column, color));
            }
            if let Some(base) = cell.ch() {
                let span = if cell.is_wide() { 2 * width } else { width };
                let mut shift = None;
                for c in std::iter::once(base).chain(
                    cell.is_marked()
                        .then(|| source.marks(column))
                        .into_iter()
                        .flatten(),
                ) {
                    let Some(glyph) = self.glyph(c, look.face) else {
                        complete = false;
                        break 'cells;
                    };
                    let shift = *shift.get_or_insert_with(|| centering(span, glyph));
                    if glyph.size[0] > 0 {
                        row.glyphs.push(textured(
                            left + shift + i32::from(glyph.left),
                            top + metrics.ascent - i32::from(glyph.top),
                            glyph,
                            look.foreground,
                        ));
                    }
                }
            }
            if look.attrs.contains(Attrs::ANY_UNDERLINE) {
                if let Some(pattern) = pattern_of(look.attrs) {
                    let Some(glyph) = self.pattern(pattern) else {
                        complete = false;
                        break 'cells;
                    };
                    if glyph.size[0] > 0 {
                        row.glyphs.push(textured(
                            left,
                            top + i32::from(glyph.top),
                            glyph,
                            look.underline,
                        ));
                    }
                } else {
                    row.glyphs.push(solid(
                        left,
                        top + metrics.underline,
                        width,
                        metrics.stroke as i32,
                        look.underline,
                        u8::MAX,
                    ));
                }
            }
            if look.attrs.contains(Attrs::DOUBLE_UNDERLINE) {
                row.glyphs.push(solid(
                    left,
                    top + metrics.underline + 2 * metrics.stroke as i32,
                    width,
                    metrics.stroke as i32,
                    look.underline,
                    u8::MAX,
                ));
            }
            if look.attrs.contains(Attrs::STRIKETHROUGH) {
                row.glyphs.push(solid(
                    left,
                    top + metrics.strikeout,
                    width,
                    metrics.stroke as i32,
                    look.foreground,
                    u8::MAX,
                ));
            }
        }
        if body < term.cols() && fill.map(|(_, color)| color) != tail.background {
            if let Some((start, color)) = fill {
                row.backgrounds.push(strip(start, body, color));
            }
            fill = tail.background.map(|color| (body, color));
        }
        if let Some((start, color)) = fill {
            row.backgrounds.push(strip(start, term.cols(), color));
        }
        if source.is_failed() {
            row.backgrounds.push(solid(
                (padding - 2 * metrics.stroke as i32).max(padding - self.padding),
                top,
                2 * metrics.stroke as i32,
                height,
                term.palette().indexed(9),
                u8::MAX,
            ));
        }
        row.dirty = true;
        self.sheet.rows[line] = row;
        complete
    }
}
