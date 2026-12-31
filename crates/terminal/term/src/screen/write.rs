use std::sync::LazyLock;

use hc_internal::ucd::{self, BinaryProperty, GraphemeBreak, Property};

use crate::row::{MAX_MARKS, Row};
use crate::{Ambiguous, Cursor, Modes, Term};

const PRESENTATION: char = '\u{FE0F}';

static EMOJI: LazyLock<Vec<(u32, u32)>> =
    LazyLock::new(|| ucd::property_ranges(Property::Binary(BinaryProperty::Emoji)));

fn emoji(c: char) -> bool {
    let code = u32::from(c);
    let index = EMOJI.partition_point(|&(_, end)| end < code);
    EMOJI.get(index).is_some_and(|&(start, _)| start <= code)
}

fn joins(row: &Row, column: usize, next: GraphemeBreak) -> bool {
    let Some(base) = row.cell(column).ch() else {
        return false;
    };
    let mut last = GraphemeBreak::Control;
    let mut joiner = false;
    let mut regional = 0_usize;
    let mut count = 0;
    for c in std::iter::once(base).chain(row.marks(column)) {
        let class = ucd::grapheme_break(u32::from(c));
        joiner = last == GraphemeBreak::ExtendedPictographic && class == GraphemeBreak::Zwj;
        regional = if class == GraphemeBreak::RegionalIndicator {
            regional + 1
        } else {
            0
        };
        if class != GraphemeBreak::Extend || last != GraphemeBreak::ExtendedPictographic {
            last = class;
        }
        count += 1;
    }
    count <= MAX_MARKS
        && ucd::grapheme_joins(last, next)
        && !(last == GraphemeBreak::Zwj && next == GraphemeBreak::ExtendedPictographic && !joiner)
        && !(last == GraphemeBreak::RegionalIndicator
            && next == GraphemeBreak::RegionalIndicator
            && regional.is_multiple_of(2))
}

#[inline]
fn width(c: char) -> Option<usize> {
    match c {
        '\u{3041}'..='\u{3096}'
        | '\u{30A1}'..='\u{30FA}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{FF01}'..='\u{FF60}' => Some(2),
        '\u{A1}'..='\u{AC}'
        | '\u{AE}'..='\u{2FF}'
        | '\u{391}'..='\u{3A1}'
        | '\u{3A3}'..='\u{3FF}'
        | '\u{400}'..='\u{482}'
        | '\u{2500}'..='\u{259F}' => Some(1),
        _ => dartel_width::width(c),
    }
}

#[inline]
fn wide_width(c: char) -> Option<usize> {
    match c {
        '\u{3041}'..='\u{3096}'
        | '\u{30A1}'..='\u{30FA}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{FF01}'..='\u{FF60}' => Some(2),
        '\u{2500}'..='\u{259F}' | '\u{E0B0}'..='\u{E0B3}' => Some(1),
        _ => dartel_width::width_cjk(c),
    }
}

#[inline]
fn measure<const WIDE: bool>(c: char) -> Option<usize> {
    if WIDE { wide_width(c) } else { width(c) }
}

impl Term {
    #[inline]
    pub(crate) fn write_ascii(&mut self, bytes: &[u8]) {
        if !self.fast_print {
            for &byte in bytes {
                self.write_char(char::from(byte));
            }
            return;
        }
        let style = self.pen_id();
        let cols = self.cols();
        let Cursor {
            line,
            column,
            pending_wrap,
        } = self.cursor;
        if !pending_wrap
            && column + bytes.len() < cols
            && let Some(&last) = bytes.last()
        {
            self.grid.row_mut(line).write_ascii(column, bytes, style);
            self.touch(line);
            self.cursor.column = column + bytes.len();
            self.last_char = Some(char::from(last));
            return;
        }
        self.cluster = None;
        let mut rest = bytes;
        while !rest.is_empty() {
            if self.cursor.pending_wrap {
                self.wrap();
            }
            let Cursor { line, column, .. } = self.cursor;
            let count = rest.len().min(cols - column);
            self.grid
                .row_mut(line)
                .write_ascii(column, &rest[..count], style);
            self.touch(line);
            rest = &rest[count..];
            if column + count < cols {
                self.cursor.column = column + count;
            } else if self.modes.contains(Modes::AUTOWRAP) {
                self.cursor.column = cols - 1;
                self.cursor.pending_wrap = true;
            } else {
                self.cursor.column = cols - 1;
                if let Some(last) = rest.last() {
                    self.grid.row_mut(line).write_ascii(
                        cols - 1,
                        std::slice::from_ref(last),
                        style,
                    );
                }
                break;
            }
        }
        self.last_char = bytes
            .last()
            .map(|&byte| char::from(byte))
            .or(self.last_char);
    }

    pub(crate) fn write_chars(&mut self, chars: &[char]) {
        if self.modes.contains(Modes::GRAPHEME) {
            std::hint::cold_path();
            for &c in chars {
                self.write_char(c);
            }
            return;
        }
        match self.ambiguous {
            Ambiguous::Narrow => self.write_run::<false>(chars),
            Ambiguous::Wide => {
                std::hint::cold_path();
                self.write_run::<true>(chars);
            }
        }
    }

    fn write_run<const WIDE: bool>(&mut self, chars: &[char]) {
        let mut rest = chars;
        while let Some(&first) = rest.first() {
            let taken = self.write_span::<WIDE>(rest);
            if taken == 0 {
                self.write_one::<WIDE>(first);
                rest = &rest[1..];
            } else {
                rest = &rest[taken..];
            }
        }
    }

    fn write_span<const WIDE: bool>(&mut self, chars: &[char]) -> usize {
        if !self.fast_print || self.cursor.pending_wrap {
            return 0;
        }
        let style = self.pen_id();
        let cols = self.cols();
        let Cursor { line, column, .. } = self.cursor;
        let (end, taken) = self.grid.row_mut(line).write_span(
            column,
            cols,
            chars
                .iter()
                .map_while(|&c| measure::<WIDE>(c).map(|width| (c, width))),
            style,
        );
        if let Some(&last) = chars[..taken].last() {
            self.touch(line);
            self.cursor.column = end;
            self.last_char = Some(last);
        }
        taken
    }

    pub(crate) fn write_char(&mut self, c: char) {
        match self.ambiguous {
            Ambiguous::Narrow => self.write_one::<false>(c),
            Ambiguous::Wide => self.write_one::<true>(c),
        }
    }

    fn write_one<const WIDE: bool>(&mut self, c: char) {
        let c = if self.fast_print {
            c
        } else {
            self.charsets[self.shift].translate(c)
        };
        let Some(width) = (if WIDE && !self.fast_print && self.charsets[self.shift].draws(c) {
            Some(1)
        } else {
            measure::<WIDE>(c)
        }) else {
            return;
        };
        let width = if self.modes.contains(Modes::GRAPHEME) {
            std::hint::cold_path();
            match self.cluster(c, width) {
                Some(width) => width,
                None => return,
            }
        } else {
            width
        };
        if width == 0 {
            self.combine(c);
            return;
        }
        if self.cursor.pending_wrap {
            self.wrap();
        }
        let cols = self.cols();
        if self.cursor.column + width > cols {
            if !self.modes.contains(Modes::AUTOWRAP) {
                return;
            }
            let blank = self.blank();
            let Cursor { line, column, .. } = self.cursor;
            self.grid.row_mut(line).erase(column..cols, blank);
            self.touch(line);
            self.wrap();
        }
        let style = self.pen_id();
        let Cursor { line, column, .. } = self.cursor;
        if self.modes.contains(Modes::INSERT) {
            let blank = self.blank();
            self.grid.row_mut(line).insert(column, width, blank);
        }
        self.grid.row_mut(line).write(column, c, width, style);
        self.touch(line);
        self.last_char = Some(c);
        self.cluster = Some((line as u16, column as u16));
        self.advance(column + width);
    }

    #[inline]
    fn advance(&mut self, end: usize) {
        let cols = self.cols();
        if end < cols {
            self.cursor.column = end;
        } else {
            self.cursor.column = cols - 1;
            self.cursor.pending_wrap = self.modes.contains(Modes::AUTOWRAP);
        }
    }

    pub(crate) fn clustered(&self, row: &Row, column: usize) -> bool {
        let span = |c| match self.ambiguous {
            Ambiguous::Narrow => width(c),
            Ambiguous::Wide => wide_width(c),
        };
        let cell = row.cell(column);
        cell.ch()
            .is_some_and(|base| cell.is_wide() != (span(base) == Some(2)))
            || row.marks(column).any(|mark| span(mark) != Some(0))
    }

    fn previous(&self) -> Option<(usize, usize)> {
        let Cursor {
            line,
            column,
            pending_wrap,
        } = self.cursor;
        let column = if pending_wrap {
            column
        } else {
            column.checked_sub(1)?
        };
        let row = self.grid.row(line);
        let column = column - usize::from(column > 0 && row.cell(column).is_spacer());
        row.cell(column).ch().map(|_| (line, column))
    }

    fn cluster(&mut self, c: char, width: usize) -> Option<usize> {
        let previous = self.previous();
        if width == 0 {
            if c == PRESENTATION
                && let Some(at) = previous
            {
                self.combine(c);
                if self.grid.row(at.0).cell(at.1).ch().is_some_and(emoji) {
                    self.widen(at);
                }
                return None;
            }
            return Some(0);
        }
        let class = ucd::grapheme_break(u32::from(c));
        if let Some(at) = previous
            && self.cluster == Some((at.0 as u16, at.1 as u16))
            && joins(self.grid.row(at.0), at.1, class)
        {
            self.combine(c);
            if width == 2 {
                self.widen(at);
            }
            return None;
        }
        Some(if class == GraphemeBreak::RegionalIndicator {
            2
        } else {
            width
        })
    }

    fn widen(&mut self, (line, column): (usize, usize)) {
        let cell = self.grid.row(line).cell(column);
        let cols = self.cols();
        if cell.is_wide() {
            return;
        }
        if column + 1 < cols {
            if self.modes.contains(Modes::INSERT) {
                let blank = self.blank();
                self.grid.row_mut(line).insert(column + 1, 1, blank);
            }
            self.grid.row_mut(line).reshape(column, 2);
            self.touch(line);
            self.advance(column + 2);
        } else if self.modes.contains(Modes::AUTOWRAP)
            && let Some(c) = cell.ch()
        {
            let marks: Vec<char> = self.grid.row(line).marks(column).collect();
            let blank = self.blank();
            self.grid.row_mut(line).erase(column..cols, blank);
            self.touch(line);
            self.wrap();
            let line = self.cursor.line;
            let row = self.grid.row_mut(line);
            row.write(0, c, 2, cell.style());
            for mark in marks {
                row.combine(0, mark);
            }
            self.touch(line);
            self.cluster = Some((line as u16, 0));
            self.advance(2);
        }
    }

    fn combine(&mut self, c: char) {
        let Cursor {
            line,
            column,
            pending_wrap,
        } = self.cursor;
        if pending_wrap || column > 0 {
            self.grid
                .row_mut(line)
                .combine(column - usize::from(!pending_wrap), c);
            self.touch(line);
        }
    }

    fn wrap(&mut self) {
        self.grid.row_mut(self.cursor.line).set_wrapped(true);
        self.cursor.column = 0;
        self.linefeed();
    }

    pub(crate) fn repeat(&mut self, count: usize) {
        if let Some(c) = self.last_char {
            for _ in 0..count {
                self.write_char(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{wide_width, width};

    #[test]
    fn width_matches_the_width_table_for_every_character() {
        for c in (0..=0x0010_FFFF).filter_map(char::from_u32) {
            assert_eq!(width(c), dartel_width::width(c), "{c:?}");
        }
    }

    #[test]
    fn wide_width_matches_the_cjk_width_table_except_for_the_characters_that_scene_draws() {
        for c in (0..=0x0010_FFFF).filter_map(char::from_u32) {
            let expected = if matches!(c, '\u{2500}'..='\u{259F}' | '\u{E0B0}'..='\u{E0B3}') {
                Some(1)
            } else {
                dartel_width::width_cjk(c)
            };
            assert_eq!(wide_width(c), expected, "{c:?}");
        }
    }
}
