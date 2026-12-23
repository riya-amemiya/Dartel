use dartel_font::REGULAR;
use dartel_term::{Palette, Term};

use super::paint::{blend, centering, solid, textured, tint};
use super::{Banner, Field, Label, Marks, Picker, Scene};

const RULE_ALPHA: u8 = 48;
const PICKER_COLUMNS: usize = 64;
const PICKER_ROWS: usize = 12;

fn tail(text: &str, cells: usize) -> &str {
    let mut used = 0;
    text.char_indices()
        .rev()
        .take_while(|(_, c)| {
            used += dartel_width::width(*c).unwrap_or(0);
            used <= cells
        })
        .last()
        .map_or("", |(index, _)| &text[index..])
}

pub(super) fn head(text: &str, cells: usize) -> &str {
    let mut used = 0;
    let end = text
        .char_indices()
        .find(|(_, c)| {
            used += dartel_width::width(*c).unwrap_or(0);
            used > cells
        })
        .map_or(text.len(), |(index, _)| index);
    &text[..end]
}

pub(super) fn cells_of(text: &str) -> usize {
    text.chars()
        .map(|c| dartel_width::width(c).unwrap_or(0))
        .sum()
}

fn line_end(text: &str, cells: usize) -> usize {
    let line = head(text, cells);
    match line.rfind(' ') {
        _ if line.len() == text.len() => line.len(),
        Some(space) if space > 0 => space,
        _ if line.is_empty() => text.chars().next().map_or(0, char::len_utf8),
        _ => line.len(),
    }
}

fn wrap(text: &str, cells: usize) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    loop {
        let end = line_end(rest, cells);
        lines.push(&rest[..end]);
        rest = rest[end..].trim_start_matches(' ');
        if rest.is_empty() {
            return lines;
        }
    }
}

fn picker_columns(cols: usize) -> (usize, usize) {
    let span = cols.min(PICKER_COLUMNS);
    ((cols - span) / 2, span)
}

fn first_shown(selected: usize, rows: usize) -> usize {
    (selected + 1).saturating_sub(rows.max(1))
}

pub(super) fn picker_caret(cols: usize, query: &str) -> usize {
    let (column, span) = picker_columns(cols);
    column + 2 + cells_of(tail(query, span.saturating_sub(3)))
}

impl Scene {
    pub(super) fn compose_banner(&mut self, term: &Term, banner: &Banner<'_>) {
        let lines = if banner.wrap {
            wrap(banner.text, term.cols())
        } else {
            vec![tail(banner.text, term.cols())]
        };
        let shown = &lines[lines.len().saturating_sub(term.lines())..];
        let first = term.lines() - shown.len();
        let metrics = self.fonts.metrics();
        let field = self.pane(term);
        let top = field.top + first as i32 * metrics.height as i32;
        self.sheet.banner = Some(top);
        let palette = term.palette();
        self.quads.push(solid(
            field.left,
            top,
            term.cols() as i32 * metrics.width as i32,
            shown.len() as i32 * metrics.height as i32,
            palette.foreground,
            u8::MAX,
        ));
        for (offset, text) in shown.iter().enumerate() {
            self.label(
                field,
                &Label {
                    line: first + offset,
                    column: 0,
                    text,
                    ink: palette.background,
                    paper: palette.foreground,
                    marks: banner.marks.after(banner.text.len() - text.len()),
                },
            );
        }
    }

    pub(super) fn compose_sticky(&mut self, term: &Term, text: &str) {
        let metrics = self.fonts.metrics();
        let (height, stroke) = (metrics.height as i32, metrics.stroke as i32);
        let width = term.cols() as i32 * metrics.width as i32;
        let field = Field {
            top: self.crest(),
            ..self.pane(term)
        };
        let palette = term.palette();
        let paper = tint(palette.background, palette.foreground);
        self.quads
            .push(solid(field.left, field.top, width, height, paper, u8::MAX));
        self.label(
            field,
            &Label {
                line: 0,
                column: 0,
                text: head(text, term.cols()),
                ink: palette.foreground,
                paper,
                marks: Marks::default(),
            },
        );
        self.quads.push(solid(
            field.left,
            field.top + height - stroke,
            width,
            stroke,
            palette.foreground,
            RULE_ALPHA,
        ));
    }

    pub(super) fn compose_picker(&mut self, palette: &Palette, picker: &Picker<'_>) {
        let field = self.field();
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let (column, span) = picker_columns(field.cols);
        let rows = picker
            .choices
            .len()
            .min(PICKER_ROWS)
            .min(field.lines.saturating_sub(1));
        let first = first_shown(picker.selected, rows);
        let paper = tint(palette.background, palette.foreground);
        let left = field.left + column as i32 * width;
        self.quads.push(solid(
            left,
            field.top,
            span as i32 * width,
            (rows + 1) as i32 * height,
            paper,
            u8::MAX,
        ));
        let query = tail(picker.query, span.saturating_sub(3));
        for (column, text, marks) in [
            (column, ">", Marks::default()),
            (
                column + 2,
                query,
                picker.marks.after(picker.query.len() - query.len()),
            ),
        ] {
            self.label(
                field,
                &Label {
                    line: 0,
                    column,
                    text,
                    ink: palette.foreground,
                    paper,
                    marks,
                },
            );
        }
        self.quads.push(solid(
            field.left + (column + 2 + cells_of(query)) as i32 * width,
            field.top,
            2 * metrics.stroke as i32,
            height,
            palette.foreground,
            u8::MAX,
        ));
        self.quads.push(solid(
            left,
            field.top + height - metrics.stroke as i32,
            span as i32 * width,
            metrics.stroke as i32,
            palette.foreground,
            RULE_ALPHA,
        ));
        for (offset, choice) in picker.choices[first..first + rows].iter().enumerate() {
            let line = offset + 1;
            let (back, ink) = if first + offset == picker.selected {
                (self.selection, self.ink.unwrap_or(palette.foreground))
            } else {
                (paper, palette.foreground)
            };
            self.quads.push(solid(
                left,
                field.top + line as i32 * height,
                span as i32 * width,
                height,
                back,
                u8::MAX,
            ));
            let room = span.saturating_sub(2);
            let hint = cells_of(&choice.hint);
            let fits = hint + 2 < room;
            self.label(
                field,
                &Label {
                    line,
                    column: column + 1,
                    text: head(&choice.text, if fits { room - hint - 2 } else { room }),
                    ink,
                    paper: back,
                    marks: Marks::default(),
                },
            );
            if fits {
                self.label(
                    field,
                    &Label {
                        line,
                        column: column + span - 1 - hint,
                        text: &choice.hint,
                        ink: blend(ink, back),
                        paper: back,
                        marks: Marks::default(),
                    },
                );
            }
        }
    }

    pub(super) fn pane(&self, term: &Term) -> Field {
        Field {
            left: self.left(),
            top: self.top(),
            cols: term.cols(),
            lines: term.lines(),
        }
    }

    pub(super) fn label(&mut self, field: Field, label: &Label<'_>) {
        let metrics = self.fonts.metrics();
        let (width, height) = (metrics.width as i32, metrics.height as i32);
        let top = field.top + label.line as i32 * height;
        let mut column = label.column;
        for (at, c) in label.text.char_indices() {
            let cells = dartel_width::width(c).unwrap_or(0);
            if cells == 0 || column + cells > field.cols {
                continue;
            }
            let left = field.left + column as i32 * width;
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
            if let Some([offset, thickness]) = label.marks.underline(at, metrics) {
                self.quads.push(solid(
                    left,
                    top + offset,
                    span,
                    thickness,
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
    use super::{PICKER_COLUMNS, cells_of, first_shown, head, picker_caret, picker_columns, wrap};

    #[test]
    fn wrap_keeps_a_short_text_on_one_line() {
        assert_eq!(wrap("settings loaded", 20), ["settings loaded"]);
    }

    #[test]
    fn wrap_breaks_a_long_text_at_the_last_space_that_fits() {
        assert_eq!(
            wrap("line 2: `colors.cursor` has an alpha channel", 20),
            ["line 2:", "`colors.cursor` has", "an alpha channel"]
        );
    }

    #[test]
    fn wrap_breaks_at_a_space_right_after_a_full_line() {
        assert_eq!(wrap("abcd efgh", 4), ["abcd", "efgh"]);
    }

    #[test]
    fn wrap_cuts_a_word_longer_than_the_line() {
        assert_eq!(
            wrap("from /home/user/.config/dartel", 10),
            ["from", "/home/user", "/.config/d", "artel"]
        );
    }

    #[test]
    fn wrap_moves_a_wide_character_that_does_not_fit_to_the_next_line() {
        assert_eq!(
            wrap("\u{8a2d}\u{5b9a}\u{3092}\u{8aad}\u{307f}", 5),
            ["\u{8a2d}\u{5b9a}", "\u{3092}\u{8aad}", "\u{307f}"]
        );
    }

    #[test]
    fn wrap_gives_a_wide_character_its_own_line_in_one_cell() {
        assert_eq!(wrap("\u{8a2d}\u{5b9a}", 1), ["\u{8a2d}", "\u{5b9a}"]);
    }

    #[test]
    fn wrap_keeps_an_empty_text_as_one_empty_line() {
        assert_eq!(wrap("", 10), [""]);
    }

    #[test]
    fn wrap_drops_the_spaces_at_a_break() {
        assert_eq!(wrap("abcd   efgh  ", 4), ["abcd", "efgh"]);
    }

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

    #[test]
    fn first_shown_row_of_an_empty_list_is_the_top() {
        assert_eq!(first_shown(0, 0), 0);
    }
}
