use dartel_font::Ligature;
use dartel_term::{Cell, Modes, Term};

use super::drawn::drawn;
use super::paint::{centering, face, look, textured};
use super::{Row, Scene};
use crate::gpu::Quad;

fn joinable(cell: Cell) -> bool {
    cell.ch().is_some_and(|c| !drawn(u32::from(c)))
        && !cell.is_wide()
        && !cell.is_spacer()
        && !cell.is_marked()
}

fn runs(cells: &[Cell]) -> impl Iterator<Item = (usize, &[Cell])> {
    cells
        .chunk_by(|a, b| a.style() == b.style() && joinable(*a) && joinable(*b))
        .scan(0, |column, run| {
            let start = *column;
            *column += run.len();
            Some((start, run))
        })
        .filter(|(_, run)| run.len() > 1)
}

pub(super) fn swap(
    glyphs: &mut Vec<Quad>,
    from: usize,
    nominal: Option<Quad>,
    joined: Option<Quad>,
) -> usize {
    let found = nominal
        .and_then(|nominal| glyphs[from..].iter().position(|quad| *quad == nominal))
        .map(|position| from + position);
    match (found, joined) {
        (Some(position), Some(quad)) => {
            glyphs[position] = quad;
            position + 1
        }
        (Some(position), None) => {
            glyphs.remove(position);
            position
        }
        (None, Some(quad)) => {
            glyphs.insert(from, quad);
            from + 1
        }
        (None, None) => from,
    }
}

impl Scene {
    pub(super) fn ligate_rows(&mut self, term: &Term) -> bool {
        !self.fonts.ligatures()
            || (0..term.lines()).all(|line| {
                !(self.sheet.stale || term.damage().line(line)) || self.ligate(term, line)
            })
    }

    fn ligate(&mut self, term: &Term, line: usize) -> bool {
        let source = term.visible_row(line);
        let cells = &source.cells()[..source.used().min(term.cols())];
        self.joins.clear();
        for (column, run) in runs(cells) {
            self.text.clear();
            self.text.extend(run.iter().filter_map(|cell| cell.ch()));
            self.joins.extend(
                self.fonts
                    .shape(&self.text, face(term.style(run[0].style()).attrs))
                    .iter()
                    .map(|ligature| Ligature {
                        start: column + ligature.start,
                        ..*ligature
                    }),
            );
        }
        if self.joins.is_empty() {
            return true;
        }
        let joins = std::mem::take(&mut self.joins);
        let mut row = std::mem::take(&mut self.sheet.rows[line]);
        let complete = self
            .join_glyphs(term, line, cells, &joins, &mut row)
            .is_some();
        self.sheet.rows[line] = row;
        self.joins = joins;
        complete
    }

    fn join_glyphs(
        &mut self,
        term: &Term,
        line: usize,
        cells: &[Cell],
        joins: &[Ligature],
        row: &mut Row,
    ) -> Option<()> {
        let metrics = self.fonts.metrics();
        let width = metrics.width as i32;
        let top = self.top() + line as i32 * metrics.height as i32;
        let reverse = term.modes().contains(Modes::REVERSE_VIDEO);
        let mut index = 0;
        for ligature in joins {
            let look = look(
                term.style(cells[ligature.start].style()),
                term.palette(),
                reverse,
            );
            let glyph = self.shaped_glyph(ligature.glyph, self.fonts.face(look.face))?;
            for offset in 0..ligature.cells {
                let left = self.left() + (ligature.start + offset) as i32 * width;
                let nominal = self.glyph(cells[ligature.start + offset].ch()?, look.face)?;
                index = swap(
                    &mut row.glyphs,
                    index,
                    (nominal.size[0] > 0).then(|| {
                        textured(
                            left + centering(width, nominal) + i32::from(nominal.left),
                            top + metrics.ascent - i32::from(nominal.top),
                            nominal,
                            look.foreground,
                        )
                    }),
                    (offset == 0 && glyph.size[0] > 0).then(|| {
                        textured(
                            left + centering(ligature.cells as i32 * width, glyph)
                                + i32::from(glyph.left),
                            top + metrics.ascent - i32::from(glyph.top),
                            glyph,
                            look.foreground,
                        )
                    }),
                );
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use dartel_term::{Cell, Rgb, Term};
    use dartel_vt::Parser;

    use super::super::paint::solid;
    use super::{Quad, runs, swap};

    fn spans(input: &str) -> Vec<(usize, usize)> {
        let mut term = Term::new(1, 20, 0);
        Parser::new().advance(&mut term, input.as_bytes());
        let row = term.visible_row(0);
        let cells: Vec<Cell> = row.cells()[..row.used()].to_vec();
        runs(&cells)
            .map(|(start, run)| (start, run.len()))
            .collect()
    }

    fn quad(x: i32) -> Quad {
        solid(x, 0, 1, 1, Rgb::new(1, 2, 3), u8::MAX)
    }

    #[test]
    fn run_covers_a_line_of_one_style() {
        assert_eq!(spans("a->b"), [(0, 4)]);
    }

    #[test]
    fn style_change_splits_a_run() {
        assert_eq!(spans("a-\x1b[31m>b"), [(0, 2), (2, 2)]);
    }

    #[test]
    fn wide_character_ends_a_run() {
        assert_eq!(spans("ab\u{65E5}cd"), [(0, 2), (4, 2)]);
    }

    #[test]
    fn cell_with_a_combining_mark_ends_a_run() {
        assert_eq!(spans("abc\u{0301}de"), [(0, 2), (3, 2)]);
    }

    #[test]
    fn drawn_box_character_ends_a_run() {
        assert_eq!(spans("ab\u{2500}cd"), [(0, 2), (3, 2)]);
    }

    #[test]
    fn default_cell_ends_a_run() {
        assert_eq!(spans("ab\x1b[3Ccd"), [(0, 2), (5, 2)]);
    }

    #[test]
    fn single_cell_is_not_a_run() {
        assert_eq!(spans("a\x1b[31mb\x1b[32mcd"), [(2, 2)]);
    }

    #[test]
    fn swap_replaces_the_nominal_quad_with_the_ligature() {
        let mut glyphs = vec![quad(0), quad(1), quad(2)];
        assert_eq!(swap(&mut glyphs, 0, Some(quad(1)), Some(quad(9))), 2);
        assert_eq!(glyphs, [quad(0), quad(9), quad(2)]);
    }

    #[test]
    fn swap_removes_the_nominal_quad_of_a_covered_cell() {
        let mut glyphs = vec![quad(0), quad(1), quad(2)];
        assert_eq!(swap(&mut glyphs, 0, Some(quad(1)), None), 1);
        assert_eq!(glyphs, [quad(0), quad(2)]);
    }

    #[test]
    fn swap_inserts_the_ligature_where_the_cell_drew_nothing() {
        let mut glyphs = vec![quad(0), quad(2)];
        assert_eq!(swap(&mut glyphs, 1, None, Some(quad(9))), 2);
        assert_eq!(glyphs, [quad(0), quad(9), quad(2)]);
    }

    #[test]
    fn swap_searches_only_after_the_previous_ligature() {
        let mut glyphs = vec![quad(1), quad(2), quad(1)];
        assert_eq!(swap(&mut glyphs, 1, Some(quad(1)), Some(quad(9))), 3);
        assert_eq!(glyphs, [quad(1), quad(2), quad(9)]);
    }
}
