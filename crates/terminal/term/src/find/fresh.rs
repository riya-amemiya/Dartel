use super::Fresh;
use super::text::{copy, rows};
use crate::{Modes, Term};

impl Term {
    pub fn position(&mut self) -> u32 {
        let position = self.grid.epoch();
        self.count_epochs_from(position.saturating_add(1));
        position
    }

    #[must_use]
    pub fn since(&self, position: u32) -> Option<Fresh> {
        if position >= self.grid.epoch() {
            return None;
        }
        let (primary, alternate) = if self.modes.contains(Modes::ALTERNATE) {
            (&self.inactive, Some(&self.grid))
        } else {
            (&self.grid, None)
        };
        let parts: Vec<Vec<u8>> = [Some(primary), alternate]
            .into_iter()
            .flatten()
            .filter_map(|grid| {
                let (first, last) = (grid.first_since(position)?, grid.last_text()?);
                (first <= last).then(|| copy(grid, rows(grid, first, last)))
            })
            .collect();
        Some(Fresh {
            text: String::from_utf8_lossy(&parts.join(&b'\n')).into_owned(),
            lost: primary.lost_since(position),
        })
    }
}
