use crate::charset::Charset;
use crate::graphics::Graphics;
use crate::replay::Mark;
use crate::{Cell, Cursor, Modes, Outbox, Saved, Style, StyleId, Term};

impl Term {
    pub(crate) fn set_alternate(&mut self, enable: bool, clear: bool) {
        if enable == self.modes.contains(Modes::ALTERNATE) {
            return;
        }
        std::mem::swap(&mut self.grid, &mut self.inactive);
        std::mem::swap(&mut self.saved, &mut self.inactive_saved);
        std::mem::swap(&mut self.keyboard, &mut self.inactive_keyboard);
        self.modes.set(Modes::ALTERNATE, enable);
        if enable && clear {
            let blank = self.blank();
            self.clear_relatives();
            self.grid.clear(blank);
        }
        self.display_offset = 0;
        self.damage.full = true;
    }

    pub(crate) fn count_epochs_from(&mut self, epoch: u32) {
        self.grid.set_epoch(epoch);
        self.inactive.set_epoch(epoch);
    }

    pub(crate) fn alignment_test(&mut self) {
        let (lines, cols) = (self.lines(), self.cols());
        for line in 0..lines {
            self.grid
                .row_mut(line)
                .reset(cols, Cell::ascii(b'E', StyleId::DEFAULT));
        }
        self.top = 0;
        self.bottom = lines - 1;
        self.cursor = Cursor::default();
        self.damage.full = true;
    }

    pub(crate) fn soft_reset(&mut self) {
        self.modes.set(Modes::CURSOR_VISIBLE, true);
        self.modes.set(Modes::AUTOWRAP, true);
        self.modes.set(Modes::ORIGIN, false);
        self.modes.set(Modes::INSERT, false);
        self.modes.set(Modes::APP_CURSOR, false);
        self.modes.set(Modes::APP_KEYPAD, false);
        self.top = 0;
        self.bottom = self.lines() - 1;
        self.pen.style = Style::default();
        self.restyle();
        self.charsets = [Charset::default(); 4];
        self.shift = 0;
        self.saved = Saved::default();
        self.cursor.pending_wrap = false;
        self.refresh_fast_print();
    }

    pub(crate) fn reset(&mut self) {
        let (shape, blinking) = (self.base_shape, self.base_blink);
        let scrolled = self.grid.scrolled().max(self.inactive.scrolled());
        let epoch = self.grid.epoch();
        *self = Term {
            outbox: Outbox {
                title_changed: !self.title.is_empty(),
                progress_changed: self.outbox.progress_changed || self.progress.is_some(),
                ..std::mem::take(&mut self.outbox)
            },
            graphics: Graphics::new(self.graphics.cell()),
            ambiguous: self.ambiguous,
            graphemes: self.graphemes,
            commands: std::mem::take(&mut self.commands),
            ..Term::with_palette(
                self.lines(),
                self.cols(),
                self.history_limit,
                self.base_palette.clone(),
            )
        };
        self.grid.count_from(scrolled);
        self.count_epochs_from(epoch);
        self.set_default_cursor(shape, blinking);
        self.outbox.marks.note(Mark::Reset);
    }
}
