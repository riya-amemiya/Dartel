use dartel_font::REGULAR;
use dartel_term::Term;
use unicode_width::UnicodeWidthChar;

use super::paint::{blend, centering, solid, textured, tint};
use super::{Label, Picker, SELECTION, Scene};

const RULE_ALPHA: u8 = 48;
const PICKER_COLUMNS: usize = 64;
const PICKER_ROWS: usize = 12;

pub(super) fn tail(text: &str, cells: usize) -> &str {
    let mut used = 0;
    text.char_indices()
        .rev()
        .take_while(|(_, c)| {
            used += c.width().unwrap_or(0);
            used <= cells
        })
        .last()
        .map_or("", |(index, _)| &text[index..])
}

fn head(text: &str, cells: usize) -> &str {
    let mut used = 0;
    let end = text
        .char_indices()
        .find(|(_, c)| {
            used += c.width().unwrap_or(0);
            used > cells
        })
        .map_or(text.len(), |(index, _)| index);
    &text[..end]
}

pub(super) fn cells_of(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

fn picker_columns(cols: usize) -> (usize, usize) {
    let span = cols.min(PICKER_COLUMNS);
    ((cols - span) / 2, span)
}

fn first_shown(selected: usize, rows: usize) -> usize {
    (selected + 1).saturating_sub(rows)
}

#[must_use]
pub fn picker_caret(cols: usize, query: &str) -> usize {
    let (column, span) = picker_columns(cols);
    column + 2 + cells_of(tail(query, span.saturating_sub(3)))
}

impl Scene {
    pub(super) fn compose_sticky(&mut self, term: &Term, text: &str) {
        let metrics = self.fonts.metrics();
        let (height, stroke) = (metrics.height as i32, metrics.stroke as i32);
        let width = term.cols() as i32 * metrics.width as i32;
        let palette = term.palette();
        let paper = tint(palette.background, palette.foreground);
        self.quads.push(solid(
            self.padding,
            self.top(),
            width,
            height,
            paper,
            u8::MAX,
        ));
        self.label(
            term,
            &Label {
                line: 0,
                column: 0,
                text: head(text, term.cols()),
                ink: palette.foreground,
                paper,
                underlined: false,
            },
        );
        self.quads.push(solid(
            self.padding,
            self.top() + height - stroke,
            width,
            stroke,
            palette.foreground,
            RULE_ALPHA,
        ));
    }

    pub(super) fn compose_picker(&mut self, term: &Term, picker: &Picker<'_>) {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let (column, span) = picker_columns(term.cols());
        let rows = picker
            .choices
            .len()
            .min(PICKER_ROWS)
            .min(term.lines().saturating_sub(1));
        let first = first_shown(picker.selected, rows);
        let palette = term.palette();
        let paper = tint(palette.background, palette.foreground);
        let left = self.padding + column as i32 * width;
        self.quads.push(solid(
            left,
            self.top(),
            span as i32 * width,
            (rows + 1) as i32 * height,
            paper,
            u8::MAX,
        ));
        let query = tail(picker.query, span.saturating_sub(3));
        for (column, text) in [(column, ">"), (column + 2, query)] {
            self.label(
                term,
                &Label {
                    line: 0,
                    column,
                    text,
                    ink: palette.foreground,
                    paper,
                    underlined: false,
                },
            );
        }
        self.quads.push(solid(
            self.padding + (column + 2 + cells_of(query)) as i32 * width,
            self.top(),
            2 * metrics.stroke as i32,
            height,
            palette.foreground,
            u8::MAX,
        ));
        self.quads.push(solid(
            left,
            self.top() + height - metrics.stroke as i32,
            span as i32 * width,
            metrics.stroke as i32,
            palette.foreground,
            RULE_ALPHA,
        ));
        for (offset, choice) in picker.choices[first..first + rows].iter().enumerate() {
            let line = offset + 1;
            let back = if first + offset == picker.selected {
                SELECTION
            } else {
                paper
            };
            self.quads.push(solid(
                left,
                self.top() + line as i32 * height,
                span as i32 * width,
                height,
                back,
                u8::MAX,
            ));
            let room = span.saturating_sub(2);
            let hint = cells_of(&choice.hint);
            let fits = hint + 2 < room;
            self.label(
                term,
                &Label {
                    line,
                    column: column + 1,
                    text: head(&choice.text, if fits { room - hint - 2 } else { room }),
                    ink: palette.foreground,
                    paper: back,
                    underlined: false,
                },
            );
            if fits {
                self.label(
                    term,
                    &Label {
                        line,
                        column: column + span - 1 - hint,
                        text: &choice.hint,
                        ink: blend(palette.foreground, back),
                        paper: back,
                        underlined: false,
                    },
                );
            }
        }
    }

    pub(super) fn label(&mut self, term: &Term, label: &Label<'_>) {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let top = self.top() + label.line as i32 * height;
        let mut column = label.column;
        for c in label.text.chars() {
            let cells = c.width().unwrap_or(0);
            if cells == 0 || column + cells > term.cols() {
                continue;
            }
            let left = self.padding + column as i32 * width;
            let span = cells as i32 * width;
            self.quads
                .push(solid(left, top, span, height, label.paper, u8::MAX));
            if let Some(glyph) = self.glyph(c, REGULAR)
                && glyph.size[0] > 0
            {
                self.quads.push(textured(
                    left + centering(span, glyph) + i32::from(glyph.left),
                    top + metrics.ascent - i32::from(glyph.top),
                    glyph,
                    label.ink,
                ));
            }
            if label.underlined {
                self.quads.push(solid(
                    left,
                    top + metrics.underline,
                    span,
                    metrics.stroke as i32,
                    label.ink,
                    u8::MAX,
                ));
            }
            column += cells;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PICKER_COLUMNS, cells_of, first_shown, head, picker_caret, picker_columns};

    #[test]
    fn head_keeps_the_text_that_fits() {
        assert_eq!(head("Close Tab", 5), "Close");
    }

    #[test]
    fn head_keeps_a_short_text_whole() {
        assert_eq!(head("Copy", 10), "Copy");
    }

    #[test]
    fn head_counts_wide_characters_as_two_cells() {
        assert_eq!(head("\u{30bf}\u{30d6}\u{3092}", 5), "\u{30bf}\u{30d6}");
    }

    #[test]
    fn cells_count_wide_characters_twice() {
        assert_eq!(cells_of("a\u{30bf}b"), 4);
    }

    #[test]
    fn picker_is_centered_in_a_wide_screen() {
        assert_eq!(picker_columns(100), (18, PICKER_COLUMNS));
    }

    #[test]
    fn picker_takes_the_whole_width_of_a_narrow_screen() {
        assert_eq!(picker_columns(40), (0, 40));
    }

    #[test]
    fn picker_caret_follows_the_query() {
        assert_eq!(picker_caret(100, "ta"), 22);
    }

    #[test]
    fn picker_caret_stays_inside_a_long_query() {
        assert_eq!(picker_caret(20, &"x".repeat(40)), 19);
    }

    #[test]
    fn first_shown_row_is_the_top_while_the_selection_fits() {
        assert_eq!(first_shown(3, 12), 0);
    }

    #[test]
    fn first_shown_row_follows_a_selection_below_the_list() {
        assert_eq!(first_shown(15, 12), 4);
    }
}
