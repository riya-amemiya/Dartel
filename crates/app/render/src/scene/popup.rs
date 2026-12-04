use dartel_font::REGULAR;
use dartel_term::{Palette, Rgb};
use unicode_width::UnicodeWidthChar;

use super::paint::{blend, centering, solid, textured, tint};
use super::text::cells_of;
use super::{Popup, Scene};

const BORDER_ALPHA: u8 = 96;
const RULE_ALPHA: u8 = 48;
const HINT_GAP: usize = 3;

fn place(at: i32, size: i32, room: i32) -> i32 {
    if at + size <= room {
        at
    } else if at >= size {
        at - size
    } else {
        (room - size).max(0)
    }
}

fn columns(text: usize, hint: usize) -> usize {
    2 + text + if hint > 0 { HINT_GAP + hint } else { 0 }
}

impl Scene {
    fn write(&mut self, text: &str, [left, top]: [i32; 2], ink: Rgb) {
        let metrics = self.fonts.metrics();
        text.chars().fold(left, |pen, c| {
            let advance = c.width().unwrap_or(0) as i32 * metrics.width as i32;
            if advance > 0
                && let Some(glyph) = self.glyph(c, REGULAR)
                && glyph.size[0] > 0
            {
                self.quads.push(textured(
                    pen + centering(advance, glyph) + i32::from(glyph.left),
                    top + metrics.ascent - i32::from(glyph.top),
                    glyph,
                    ink,
                ));
            }
            pen + advance
        });
    }

    #[cold]
    pub(super) fn compose_popup(&mut self, palette: &Palette, popup: &Popup<'_>, width: u32) {
        let metrics = self.fonts.metrics();
        let (cell, line, stroke) = (
            metrics.width as i32,
            metrics.height as i32,
            metrics.stroke as i32,
        );
        let (item, rule, edge) = (line + line / 2, line / 2, line / 4);
        let choices = popup.choices.iter().flatten();
        let text = choices.clone().map(|choice| cells_of(&choice.text)).max();
        let hint = choices.map(|choice| cells_of(&choice.hint)).max();
        let size = [
            columns(text.unwrap_or(0), hint.unwrap_or(0)) as i32 * cell,
            2 * edge
                + popup
                    .choices
                    .iter()
                    .map(|choice| if choice.is_some() { item } else { rule })
                    .sum::<i32>(),
        ];
        let left = place(popup.at[0], size[0], width as i32);
        let top = place(popup.at[1], size[1], popup.height as i32);
        let paper = tint(palette.background, palette.foreground);
        self.quads.push(solid(
            left - stroke,
            top - stroke,
            size[0] + 2 * stroke,
            size[1] + 2 * stroke,
            palette.foreground,
            BORDER_ALPHA,
        ));
        self.quads
            .push(solid(left, top, size[0], size[1], paper, u8::MAX));
        self.popup_rows.clear();
        popup
            .choices
            .iter()
            .enumerate()
            .fold(top + edge, |row, (index, choice)| {
                let Some(choice) = choice else {
                    self.quads.push(solid(
                        left + cell,
                        row + (rule - stroke) / 2,
                        size[0] - 2 * cell,
                        stroke,
                        palette.foreground,
                        RULE_ALPHA,
                    ));
                    return row + rule;
                };
                let (back, ink) = if popup.selected == Some(index) {
                    self.quads
                        .push(solid(left, row, size[0], item, self.selection, u8::MAX));
                    (self.selection, self.ink.unwrap_or(palette.foreground))
                } else {
                    (paper, palette.foreground)
                };
                let baseline = row + (item - line) / 2;
                self.write(&choice.text, [left + cell, baseline], ink);
                self.write(
                    &choice.hint,
                    [
                        left + size[0] - (1 + cells_of(&choice.hint)) as i32 * cell,
                        baseline,
                    ],
                    blend(ink, back),
                );
                self.popup_rows.push((index, [row, row + item]));
                row + item
            });
        self.popup = Some([left, top, size[0], size[1]]);
    }

    #[must_use]
    pub fn over_popup(&self, x: f64, y: f64) -> bool {
        let (column, row) = (x as i32, y as i32);
        self.popup.is_some_and(|[left, top, width, height]| {
            (left..left + width).contains(&column) && (top..top + height).contains(&row)
        })
    }

    #[must_use]
    pub fn popup_item_at(&self, x: f64, y: f64) -> Option<usize> {
        let row = y as i32;
        self.popup_rows
            .iter()
            .find(|(_, [top, bottom])| (*top..*bottom).contains(&row))
            .map(|(index, _)| *index)
            .filter(|_| self.over_popup(x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::{columns, place};

    #[test]
    fn popup_opens_at_the_pointer_when_it_fits() {
        assert_eq!(place(10, 50, 100), 10);
    }

    #[test]
    fn popup_that_fits_exactly_stays_at_the_pointer() {
        assert_eq!(place(50, 50, 100), 50);
    }

    #[test]
    fn popup_past_the_far_edge_opens_before_the_pointer() {
        assert_eq!(place(80, 50, 100), 30);
    }

    #[test]
    fn popup_that_fits_on_neither_side_touches_the_far_edge() {
        assert_eq!(place(30, 50, 60), 10);
    }

    #[test]
    fn popup_larger_than_the_window_starts_at_the_near_edge() {
        assert_eq!(place(10, 200, 100), 0);
    }

    #[test]
    fn popup_columns_hold_margins_text_gap_and_hint() {
        assert_eq!(columns(9, 7), 21);
    }

    #[test]
    fn popup_columns_leave_out_the_gap_without_hints() {
        assert_eq!(columns(9, 0), 11);
    }
}
