mod cursor;
mod edit;
mod reset;
mod write;

use super::charset::Charset;
use super::{Cell, Modes, Style, StyleId, Term};

impl Term {
    #[inline]
    pub(super) fn pen_id(&mut self) -> StyleId {
        if self.pen.stale {
            self.pen.stale = false;
            if self.pen.interned != self.pen.style {
                self.pen.id = self.intern(self.pen.style);
                self.pen.interned = self.pen.style;
            }
        }
        self.pen.id
    }

    #[inline]
    pub(super) fn blank(&mut self) -> Cell {
        if self.pen.blank_stale {
            self.pen.blank_stale = false;
            if self.pen.blank_background != self.pen.style.background {
                self.pen.blank = self.intern(Style {
                    background: self.pen.style.background,
                    ..Style::default()
                });
                self.pen.blank_background = self.pen.style.background;
            }
        }
        Cell::blank(self.pen.blank)
    }

    #[inline]
    pub(super) fn restyle(&mut self) {
        self.pen.stale = true;
        self.pen.blank_stale = true;
    }

    fn intern(&mut self, style: Style) -> StyleId {
        if let Some(id) = self.styles.intern(style) {
            return id;
        }
        self.compact_styles();
        self.styles.intern(style).unwrap_or(StyleId::DEFAULT)
    }

    fn compact_styles(&mut self) {
        let mut used = vec![false; self.styles.len()];
        used[self.pen.id.index()] = true;
        used[self.pen.blank.index()] = true;
        for row in self.grid.rows().chain(self.inactive.rows()) {
            for cell in row.cells() {
                used[cell.style().index()] = true;
            }
        }
        let (styles, remap) = self.styles.compacted(&used);
        for row in self.grid.rows_mut().chain(self.inactive.rows_mut()) {
            for cell in row.cells_mut() {
                cell.set_style(remap[cell.style().index()]);
            }
        }
        self.pen.id = remap[self.pen.id.index()];
        self.pen.blank = remap[self.pen.blank.index()];
        self.styles = styles;
    }

    #[inline]
    fn touch(&mut self, line: usize) {
        if let Some(dirty) = self.damage.lines.get_mut(line + self.display_offset) {
            *dirty = true;
        }
    }

    pub(super) fn refresh_fast_print(&mut self) {
        self.fast_print =
            !self.modes.contains(Modes::INSERT) && self.charsets[self.shift] == Charset::Ascii;
    }
}
