use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Caret {
    pub at: usize,
    pub anchor: usize,
}

impl Caret {
    pub(super) fn range(self) -> Range<usize> {
        self.at.min(self.anchor)..self.at.max(self.anchor)
    }

    pub(super) fn all(text: &str) -> Caret {
        Caret {
            at: text.len(),
            anchor: 0,
        }
    }

    pub(super) fn clamp(self, text: &str) -> Caret {
        let fit = |at: usize| {
            (0..=at.min(text.len()))
                .rev()
                .find(|&at| text.is_char_boundary(at))
                .unwrap_or(0)
        };
        Caret {
            at: fit(self.at),
            anchor: fit(self.anchor),
        }
    }

    pub(super) fn replace(&mut self, text: &mut String, with: &str) {
        let range = self.range();
        let start = range.start;
        text.replace_range(range, with);
        self.at = start + with.len();
        self.anchor = self.at;
    }
}

pub(super) fn before(text: &str, at: usize) -> usize {
    text[..at]
        .char_indices()
        .next_back()
        .map_or(0, |(at, _)| at)
}

pub(super) fn after(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

fn wordy(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub(super) fn word_before(text: &str, at: usize) -> usize {
    text[..at]
        .trim_end_matches(|c: char| !wordy(c))
        .trim_end_matches(wordy)
        .len()
}

pub(super) fn word_after(text: &str, at: usize) -> usize {
    text.len()
        - text[at..]
            .trim_start_matches(|c: char| !wordy(c))
            .trim_start_matches(wordy)
            .len()
}

pub(super) fn single(text: &str) -> String {
    text.chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !c.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Caret, after, before, single, word_after, word_before};

    #[test]
    fn caret_moves_over_whole_characters() {
        let text = "a\u{65e5}b";
        assert_eq!(after(text, 1), 4);
        assert_eq!(before(text, 4), 1);
        assert_eq!(before(text, 0), 0);
        assert_eq!(after(text, text.len()), text.len());
    }

    #[test]
    fn word_moves_skip_separators_and_stop_at_word_edges() {
        let text = "ssh -p 2200 host";
        assert_eq!(word_before(text, text.len()), 12);
        assert_eq!(word_before(text, 12), 7);
        assert_eq!(word_before(text, 3), 0);
        assert_eq!(word_after(text, 0), 3);
        assert_eq!(word_after(text, 3), 6);
        assert_eq!(word_after(text, 12), text.len());
    }

    #[test]
    fn replace_puts_the_caret_after_the_inserted_text() {
        let mut text = "hello world".to_owned();
        let mut caret = Caret { at: 6, anchor: 11 };
        caret.replace(&mut text, "there");
        assert_eq!(text, "hello there");
        assert_eq!(caret, Caret { at: 11, anchor: 11 });
    }

    #[test]
    fn clamp_moves_a_caret_back_onto_a_character_boundary() {
        assert_eq!(
            Caret { at: 2, anchor: 9 }.clamp("a\u{65e5}"),
            Caret { at: 1, anchor: 4 }
        );
    }

    #[test]
    fn pasted_line_breaks_become_spaces() {
        assert_eq!(single("one\ntwo\r\n"), "one two  ");
    }
}
