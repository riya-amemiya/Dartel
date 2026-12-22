use std::ops::Range;

use super::{Row, Started};
use crate::graphics::Tile;

impl Row {
    #[inline]
    #[must_use]
    pub fn tiles(&self) -> &[Tile] {
        self.extras
            .as_deref()
            .map_or(&[], |extras| extras.tiles.as_slice())
    }

    pub(crate) fn tiles_mut(&mut self) -> &mut [Tile] {
        self.extras
            .as_deref_mut()
            .map_or(&mut [], |extras| extras.tiles.as_mut_slice())
    }

    pub(crate) fn place(&mut self, tile: Tile) {
        self.extras.get_or_insert_default().tiles.push(tile);
    }

    pub(crate) fn retain_tiles(&mut self, keep: impl Fn(&Tile) -> bool) {
        if let Some(extras) = &mut self.extras {
            extras.tiles.retain(keep);
            self.prune();
        }
    }

    pub(super) fn prune(&mut self) {
        if self.extras.as_ref().is_some_and(|extras| {
            extras.marks.is_empty() && extras.tiles.is_empty() && extras.command.is_none()
        }) {
            self.extras = None;
        }
    }

    pub(crate) fn set_command(&mut self, command: Started) {
        self.extras.get_or_insert_default().command = Some(command);
    }

    pub(crate) fn with_command(mut self, command: Option<Started>) -> Row {
        if let Some(command) = command {
            self.set_command(command);
        }
        self
    }

    #[must_use]
    pub fn command(&self) -> Option<&str> {
        self.started().and_then(|command| command.line.as_deref())
    }

    pub(crate) fn command_number(&self) -> Option<u64> {
        self.started().map(|command| command.number)
    }

    fn started(&self) -> Option<&Started> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.command.as_ref())
    }

    pub(crate) fn uncover(&mut self, range: Range<usize>) {
        let Some(extras) = &mut self.extras else {
            return;
        };
        let overlaps = |tile: &Tile| {
            tile.fragile && tile.columns().start < range.end && range.start < tile.columns().end
        };
        if !extras.tiles.iter().any(overlaps) {
            return;
        }
        for tile in std::mem::take(&mut extras.tiles) {
            if overlaps(&tile) {
                let covered = tile.columns();
                if covered.start < range.start {
                    extras.tiles.push(tile.slice(covered.start..range.start));
                }
                if range.end < covered.end {
                    extras.tiles.push(tile.slice(range.end..covered.end));
                }
            } else {
                extras.tiles.push(tile);
            }
        }
    }

    #[inline]
    #[must_use]
    pub fn mark_entries(&self) -> &[(u16, char)] {
        self.extras
            .as_deref()
            .map_or(&[], |extras| extras.marks.as_slice())
    }

    pub fn marks(&self, column: usize) -> impl Iterator<Item = char> + '_ {
        self.extras
            .iter()
            .flat_map(|extras| &extras.marks)
            .filter(move |&&(mark, _)| usize::from(mark) == column)
            .map(|&(_, c)| c)
    }
}
