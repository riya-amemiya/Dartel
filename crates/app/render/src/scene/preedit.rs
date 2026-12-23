use std::iter::successors;
use std::ops::Range;

use dartel_font::Metrics;
use dartel_term::Term;

use super::glyphs::weight;
use super::text::{cells_of, head};
use super::{Field, Label, Overlay, Scene};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preedit {
    text: String,
    clause: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub(super) preedit: Range<usize>,
    pub(super) clause: Range<usize>,
}

fn flow(text: &str, column: usize, cols: usize) -> Vec<Range<usize>> {
    successors(
        Some(0..head(text, cols.saturating_sub(column)).len()),
        |row| {
            let rest = &text[row.end..];
            let least = rest.chars().next()?.len_utf8();
            Some(row.end..row.end + head(rest, cols).len().max(least))
        },
    )
    .collect()
}

fn place(term: &Term) -> (usize, usize) {
    let cursor = term.cursor();
    (cursor.line.min(term.lines() - 1), cursor.column)
}

impl Marks {
    pub(super) fn after(&self, cut: usize) -> Marks {
        let shift =
            |range: &Range<usize>| range.start.saturating_sub(cut)..range.end.saturating_sub(cut);
        Marks {
            preedit: shift(&self.preedit),
            clause: shift(&self.clause),
        }
    }

    pub(super) fn underline(&self, at: usize, metrics: Metrics) -> Option<[i32; 2]> {
        let thickness = if self.clause.contains(&at) {
            2 * weight(metrics)
        } else if self.preedit.contains(&at) {
            metrics.stroke
        } else {
            return None;
        } as i32;
        Some([
            metrics.underline.min(metrics.height as i32 - thickness),
            thickness,
        ])
    }
}

impl Preedit {
    #[must_use]
    pub fn new(text: String, range: Option<(usize, usize)>) -> Preedit {
        let clause = range
            .map(|(start, end)| start..end)
            .filter(|range| text.get(range.clone()).is_some())
            .unwrap_or(text.len()..text.len());
        Preedit { text, clause }
    }

    pub fn clear(&mut self) {
        *self = Preedit::default();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn clause(&self) -> Range<usize> {
        self.clause.clone()
    }

    #[must_use]
    pub fn marks(&self, start: usize) -> Marks {
        Marks {
            preedit: start..start + self.text.len(),
            clause: start + self.clause.start..start + self.clause.end,
        }
    }

    fn focus(&self, rows: &[Range<usize>]) -> usize {
        rows.iter()
            .rposition(|row| row.start < self.clause.end)
            .unwrap_or(0)
    }

    #[must_use]
    pub fn spot(&self, column: usize, cols: usize) -> (usize, usize) {
        let rows = flow(&self.text, column, cols);
        let row = self.focus(&rows);
        let before = if self.clause.is_empty() {
            0
        } else {
            self.text
                .get(rows[row].start..self.clause.start)
                .map_or(0, cells_of)
        };
        (row, before + if row == 0 { column } else { 0 })
    }

    fn rise(&self, (line, column): (usize, usize), (lines, cols): (usize, usize)) -> usize {
        let rows = flow(&self.text, column, cols);
        (line + rows.len())
            .saturating_sub(lines)
            .min(line + self.focus(&rows))
    }
}

impl Scene {
    pub(super) fn raise(&mut self, term: &Term, overlay: &Overlay<'_>) {
        let rise = overlay
            .preedit
            .filter(|_| overlay.banner.is_none())
            .map_or(0, |preedit| {
                preedit.rise(place(term), (term.lines(), term.cols())) as i32
                    * self.fonts.metrics().height as i32
            });
        if self.sheet.rise != rise {
            self.sheet.rise = rise;
            self.sheet.stale = true;
        }
    }

    pub(super) fn compose_preedit(&mut self, term: &Term, preedit: &Preedit) {
        let field = Field {
            top: self.row_top(0),
            ..self.pane(term)
        };
        let (line, column) = place(term);
        let marks = preedit.marks(0);
        let first = (self.sheet.rise / self.fonts.metrics().height as i32) as usize;
        for (offset, row) in flow(&preedit.text, column, term.cols())
            .into_iter()
            .enumerate()
            .filter(|(offset, _)| (first..first + term.lines()).contains(&(line + offset)))
        {
            self.label(
                field,
                &Label {
                    line: line + offset,
                    column: if offset == 0 { column } else { 0 },
                    text: &preedit.text[row.clone()],
                    ink: term.palette().foreground,
                    paper: term.palette().background,
                    marks: marks.after(row.start),
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Marks, Metrics, Preedit, flow};

    const NIHONGO: &str = "\u{65e5}\u{672c}\u{8a9e}";

    fn metrics(height: u32, underline: i32) -> Metrics {
        Metrics {
            width: height / 2,
            height,
            ascent: 24,
            underline,
            strikeout: 16,
            stroke: 1,
        }
    }

    fn preedit(text: &str, range: (usize, usize)) -> Preedit {
        Preedit::new(text.to_owned(), Some(range))
    }

    #[test]
    fn text_that_fits_stays_on_the_row_of_the_cursor() {
        assert_eq!(flow(NIHONGO, 4, 10).len(), 1);
    }

    #[test]
    fn text_past_the_right_edge_continues_on_the_next_row() {
        assert_eq!(flow(NIHONGO, 6, 10), [0..6, 6..9]);
    }

    #[test]
    fn text_longer_than_a_row_takes_several_rows() {
        assert_eq!(flow("abcdefgh", 2, 3), [0..1, 1..4, 4..7, 7..8]);
    }

    #[test]
    fn wide_character_that_fits_half_moves_to_the_next_row() {
        assert_eq!(flow(NIHONGO, 7, 10), [0..3, 3..9]);
    }

    #[test]
    fn wide_character_in_the_last_column_leaves_the_first_row_empty() {
        assert_eq!(flow(NIHONGO, 9, 10), [0..0, 0..9]);
    }

    #[test]
    fn combining_mark_stays_on_the_full_row_of_its_base() {
        assert_eq!(flow("\u{304b}\u{3099}\u{304d}", 8, 10), [0..6, 6..9]);
    }

    #[test]
    fn wide_characters_take_one_row_each_in_a_single_column() {
        assert_eq!(flow(NIHONGO, 0, 1), [0..0, 0..3, 3..6, 6..9]);
    }

    #[test]
    fn text_without_a_range_has_an_empty_clause_at_its_end() {
        assert_eq!(Preedit::new(NIHONGO.to_owned(), None).clause(), 9..9);
    }

    #[test]
    fn range_inside_a_character_gives_an_empty_clause_at_the_end() {
        assert_eq!(preedit(NIHONGO, (1, 6)).clause(), 9..9);
    }

    #[test]
    fn reversed_range_gives_an_empty_clause_at_the_end() {
        assert_eq!(preedit(NIHONGO, (6, 3)).clause(), 9..9);
    }

    #[test]
    fn marks_follow_the_place_of_the_preedit_in_a_longer_text() {
        assert_eq!(
            preedit(NIHONGO, (3, 6)).marks(5),
            Marks {
                preedit: 5..14,
                clause: 8..11
            }
        );
    }

    #[test]
    fn marks_after_a_cut_lose_the_part_before_it() {
        assert_eq!(
            preedit(NIHONGO, (3, 6)).marks(0).after(6),
            Marks {
                preedit: 0..3,
                clause: 0..0
            }
        );
    }

    #[test]
    fn underline_of_the_clause_is_thicker_than_that_of_the_rest() {
        let marks = preedit(NIHONGO, (3, 6)).marks(0);
        assert_eq!(marks.underline(0, metrics(32, 26)), Some([26, 1]));
        assert_eq!(marks.underline(3, metrics(32, 26)), Some([26, 4]));
    }

    #[test]
    fn thick_underline_stays_inside_the_cell() {
        let marks = preedit(NIHONGO, (3, 6)).marks(0);
        assert_eq!(marks.underline(3, metrics(32, 30)), Some([28, 4]));
    }

    #[test]
    fn text_after_the_preedit_has_no_underline() {
        let marks = preedit(NIHONGO, (3, 6)).marks(0);
        assert_eq!(marks.underline(9, metrics(32, 26)), None);
    }

    #[test]
    fn spot_of_typed_text_is_the_cursor_while_it_fits() {
        assert_eq!(preedit(NIHONGO, (9, 9)).spot(4, 10), (0, 4));
    }

    #[test]
    fn spot_of_typed_text_is_the_start_of_the_row_that_it_reached() {
        assert_eq!(preedit(NIHONGO, (9, 9)).spot(6, 10), (1, 0));
    }

    #[test]
    fn spot_of_a_clause_is_its_first_cell() {
        assert_eq!(preedit(NIHONGO, (3, 6)).spot(4, 10), (0, 6));
    }

    #[test]
    fn spot_of_a_clause_on_the_next_row_counts_from_the_left_edge() {
        assert_eq!(preedit(NIHONGO, (6, 9)).spot(8, 10), (1, 2));
    }

    #[test]
    fn spot_of_a_clause_on_two_rows_is_the_start_of_its_last_row() {
        assert_eq!(preedit(NIHONGO, (0, 9)).spot(6, 10), (1, 0));
    }

    #[test]
    fn empty_preedit_keeps_the_spot_at_the_cursor() {
        assert_eq!(Preedit::default().spot(9, 10), (0, 9));
    }

    #[test]
    fn preedit_that_fits_above_the_bottom_leaves_the_screen_in_place() {
        assert_eq!(preedit(NIHONGO, (9, 9)).rise((22, 6), (24, 10)), 0);
    }

    #[test]
    fn preedit_past_the_last_line_raises_the_screen_by_its_extra_rows() {
        assert_eq!(preedit(NIHONGO, (9, 9)).rise((23, 6), (24, 10)), 1);
    }

    #[test]
    fn preedit_taller_than_the_screen_keeps_its_clause_in_view() {
        assert_eq!(preedit("abcdefgh", (1, 2)).rise((1, 0), (2, 1)), 2);
    }
}
