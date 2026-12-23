use std::ops::Range;

use dartel_term::{Cell, Modes, Term};

use super::ligature::swap;
use super::paint::{centering, look, textured};
use super::{JOINER, Row, SELECTOR, Scene, Seen};

pub(super) fn linking(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}' | '\u{1F1E6}'..='\u{1F1FF}')
}

fn candidates(cells: &[Cell]) -> bool {
    cells.iter().fold(false, |found, cell| {
        found | (0x1F1E6..=0x1F3FF).contains(&cell.code())
    })
}

fn characters(marks: &[(u16, char)], column: usize, cell: Cell) -> impl Iterator<Item = char> {
    cell.ch().into_iter().chain(
        marks
            .iter()
            .filter(move |&&(mark, _)| cell.is_marked() && usize::from(mark) == column)
            .map(|&(_, c)| c),
    )
}

fn after(cells: &[Cell], column: usize) -> usize {
    column + 1 + usize::from(cells[column].is_wide())
}

fn linked(marks: &[(u16, char)], cells: &[Cell], first: usize, last: usize, next: usize) -> bool {
    let (Some(previous), Some(c)) = (cells[last].ch(), cells[next].ch()) else {
        return false;
    };
    (cells[last].is_marked()
        && marks
            .iter()
            .rfind(|&&(mark, _)| usize::from(mark) == last)
            .is_some_and(|&(_, mark)| mark == JOINER))
        || matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
        || (first == last
            && matches!(previous, '\u{1F1E6}'..='\u{1F1FF}')
            && matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
            && !own(marks, last).any(|mark| matches!(mark, '\u{1F1E6}'..='\u{1F1FF}')))
}

fn own(marks: &[(u16, char)], column: usize) -> impl Iterator<Item = char> + Clone + '_ {
    marks
        .iter()
        .filter(move |&&(mark, _)| usize::from(mark) == column)
        .map(|&(_, c)| c)
}

fn selected(marks: &[(u16, char)], cells: &[Cell], column: usize) -> bool {
    let mut own = own(marks, column);
    cells[column].is_marked()
        && (own.clone().any(|c| c == SELECTOR || linking(c))
            || (own.by_ref().any(|c| c == JOINER) && own.next().is_some()))
}

fn sequences(marks: &[(u16, char)], cells: &[Cell], found: &mut Vec<Range<usize>>) {
    let mut column = 0;
    while column < cells.len() {
        let mut last = column;
        let mut end = after(cells, column);
        while end < cells.len() && linked(marks, cells, column, last, end) {
            last = end;
            end = after(cells, end);
        }
        if last > column || selected(marks, cells, column) {
            found.push(column..end.min(cells.len()));
        }
        column = end;
    }
}

impl Scene {
    pub(super) fn unite_rows(&mut self, term: &Term) -> bool {
        if !(self.seen.joiner || self.seen.linker) {
            return true;
        }
        let Some(held) = (0..self.sheet.rows.len()).try_fold(false, |held, line| {
            if self.sheet.stale || term.damage().line(line) {
                self.unite(term, line).map(|found| held | found)
            } else {
                Some(held)
            }
        }) else {
            return false;
        };
        if !held && (self.sheet.stale || term.damage().is_full()) {
            self.seen = Seen::default();
            self.glyphs
                .retain(|&(c, _), _| !(c == JOINER || c == SELECTOR || linking(c)));
        }
        true
    }

    fn unite(&mut self, term: &Term, line: usize) -> Option<bool> {
        let source = term.visible_row(line);
        let cells = &source.cells()[..source.used().min(term.cols())];
        let marks = source.mark_entries();
        if !(marks
            .iter()
            .any(|&(_, mark)| mark == JOINER || mark == SELECTOR || linking(mark))
            || self.seen.linker && candidates(cells))
        {
            return Some(false);
        }
        self.chains.clear();
        sequences(marks, cells, &mut self.chains);
        if self.chains.is_empty() {
            return Some(true);
        }
        let chains = std::mem::take(&mut self.chains);
        let mut row = std::mem::take(&mut self.sheet.rows[line]);
        let complete = self.unite_glyphs(term, line, cells, &chains, &mut row);
        self.sheet.rows[line] = row;
        self.chains = chains;
        complete.map(|()| true)
    }

    fn unite_glyphs(
        &mut self,
        term: &Term,
        line: usize,
        cells: &[Cell],
        chains: &[Range<usize>],
        row: &mut Row,
    ) -> Option<()> {
        let metrics = self.fonts.metrics();
        let width = metrics.width as i32;
        let top = self.row_top(line);
        let reverse = term.modes().contains(Modes::REVERSE_VIDEO);
        let shown = term.visible_row(line);
        let marks = shown.mark_entries();
        let mut index = 0;
        for chain in chains {
            self.text.clear();
            for column in chain.clone().filter(|&column| !cells[column].is_spacer()) {
                self.text.extend(characters(marks, column, cells[column]));
            }
            let first = look(
                term.style(cells[chain.start].style()),
                term.palette(),
                reverse,
            );
            let Some((face, id)) = self.fonts.unite(&self.text, first.face) else {
                continue;
            };
            let glyph = self.shaped_glyph(id, face)?;
            let fit = (i32::from(glyph.advance) + width / 2) / width;
            if glyph.size[0] == 0 || fit > chain.len().max(2) as i32 {
                continue;
            }
            let mut joined = Some(textured(
                self.left()
                    + chain.start as i32 * width
                    + centering(fit.max(1) * width, glyph)
                    + i32::from(glyph.left),
                top + metrics.ascent - i32::from(glyph.top),
                glyph,
                first.foreground,
            ));
            for column in chain.clone().filter(|&column| !cells[column].is_spacer()) {
                let cell = cells[column];
                let look = look(term.style(cell.style()), term.palette(), reverse);
                let span = if cell.is_wide() { 2 * width } else { width };
                let left = self.left() + column as i32 * width;
                let mut shift = None;
                for c in characters(marks, column, cell) {
                    let nominal = self.cached(c, look.face)?;
                    let shift = *shift.get_or_insert_with(|| centering(span, nominal));
                    index = swap(
                        &mut row.glyphs,
                        index,
                        (nominal.size[0] > 0).then(|| {
                            textured(
                                left + shift + i32::from(nominal.left),
                                top + metrics.ascent - i32::from(nominal.top),
                                nominal,
                                look.foreground,
                            )
                        }),
                        joined.take(),
                    );
                }
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use dartel_term::Term;
    use dartel_vt::Parser;

    use super::{candidates, sequences};

    fn chains(input: &str) -> Vec<(usize, usize)> {
        let mut term = Term::new(1, 20, 0);
        Parser::new().advance(&mut term, input.as_bytes());
        let row = term.visible_row(0);
        let mut found = Vec::new();
        sequences(row.mark_entries(), &row.cells()[..row.used()], &mut found);
        found
            .into_iter()
            .map(|chain| (chain.start, chain.end))
            .collect()
    }

    fn candidate(input: &str) -> bool {
        let mut term = Term::new(1, 20, 0);
        Parser::new().advance(&mut term, input.as_bytes());
        let row = term.visible_row(0);
        candidates(&row.cells()[..row.used()])
    }

    #[test]
    fn regional_indicator_makes_a_line_a_candidate() {
        assert!(candidate("a\u{1F1EF}b"));
    }

    #[test]
    fn skin_tone_modifier_makes_a_line_a_candidate() {
        assert!(candidate("\u{1F44D}\u{1F3FD}"));
    }

    #[test]
    fn line_without_a_modifier_or_an_indicator_is_no_candidate() {
        assert!(!candidate("a\u{1F468}\u{4E2D}\u{1F1E5}\u{1F400}"));
    }

    #[test]
    fn joiners_link_every_member_of_a_family() {
        assert_eq!(
            chains("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}x"),
            [(0, 6)]
        );
    }

    #[test]
    fn joiner_after_a_variation_selector_continues_the_sequence() {
        assert_eq!(chains("\u{1F3F3}\u{FE0F}\u{200D}\u{1F308}x"), [(0, 3)]);
    }

    #[test]
    fn skin_tone_modifier_joins_the_emoji_before_it() {
        assert_eq!(chains("\u{1F44D}\u{1F3FD}x"), [(0, 4)]);
    }

    #[test]
    fn joiner_on_a_skin_tone_modifier_continues_the_sequence() {
        assert_eq!(chains("\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}x"), [(0, 6)]);
    }

    #[test]
    fn two_regional_indicators_form_one_flag() {
        assert_eq!(chains("\u{1F1EF}\u{1F1F5}x"), [(0, 2)]);
    }

    #[test]
    fn third_regional_indicator_stays_alone() {
        assert_eq!(chains("\u{1F1EF}\u{1F1F5}\u{1F1FA}x"), [(0, 2)]);
    }

    #[test]
    fn four_regional_indicators_form_two_flags() {
        assert_eq!(
            chains("\u{1F1EF}\u{1F1F5}\u{1F1FA}\u{1F1F8}x"),
            [(0, 2), (2, 4)]
        );
    }

    #[test]
    fn emoji_without_a_joiner_stay_apart() {
        assert_eq!(chains("\u{1F468}\u{1F469}x"), [(0, 0); 0]);
    }

    #[test]
    fn emoji_presentation_selector_makes_a_sequence_of_its_cell() {
        assert_eq!(chains("\u{2764}\u{FE0F}x"), [(0, 1)]);
    }

    #[test]
    fn emoji_presentation_selector_on_a_wide_emoji_covers_both_cells() {
        assert_eq!(chains("x\u{1F600}\u{FE0F}x"), [(1, 3)]);
    }

    #[test]
    fn keycap_makes_a_sequence_of_its_cell() {
        assert_eq!(chains("1\u{FE0F}\u{20E3}x"), [(0, 1)]);
    }

    #[test]
    fn text_presentation_selector_makes_no_sequence() {
        assert_eq!(chains("\u{2764}\u{FE0E}x"), [(0, 0); 0]);
    }

    #[test]
    fn zwj_sequence_in_one_cell_is_a_sequence() {
        assert_eq!(chains("\x1b[?2027h\u{1F468}\u{200D}\u{1F469}x"), [(0, 2)]);
    }

    #[test]
    fn flag_in_one_cell_is_a_sequence() {
        assert_eq!(chains("\x1b[?2027h\u{1F1EF}\u{1F1F5}x"), [(0, 2)]);
    }

    #[test]
    fn flags_in_one_cell_each_stay_apart() {
        assert_eq!(
            chains("\x1b[?2027h\u{1F1EF}\u{1F1F5}\u{1F1FA}\u{1F1F8}"),
            [(0, 2), (2, 4)]
        );
    }

    #[test]
    fn skin_tone_modifier_in_the_cell_of_its_emoji_is_a_sequence() {
        assert_eq!(chains("\x1b[?2027h\u{1F44D}\u{1F3FD}x"), [(0, 2)]);
    }

    #[test]
    fn trailing_joiner_in_one_cell_continues_into_the_next_cell() {
        assert_eq!(chains("\x1b[?2027h\u{1F468}\u{200D}x"), [(0, 3)]);
    }

    #[test]
    fn overwritten_member_ends_the_sequence_after_the_joiner() {
        assert_eq!(
            chains("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\x1b[1;3HX"),
            [(0, 3)]
        );
    }
}
