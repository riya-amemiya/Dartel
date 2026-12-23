use std::collections::HashSet;

use super::{Command, Tile};
use crate::{Modes, Row, Term};

impl Term {
    pub(super) fn delete(&mut self, command: &Command) {
        let kind = command.delete.to_ascii_lowercase();
        if kind == b'f' {
            let id = self.target(command);
            if let Some(animation) = self.graphics.animations.get_mut(&id) {
                animation.stale |= animation.current != 0;
                animation.frames.clear();
                animation.current = 0;
                animation.played = 0;
            }
            return;
        }
        let id = if kind == b'n' {
            self.graphics
                .numbers
                .get(&command.number)
                .copied()
                .unwrap_or(0)
        } else {
            command.id
        };
        let (cursor, column, line) = (
            self.cursor,
            (command.x as usize).wrapping_sub(1),
            (command.y as usize).wrapping_sub(1),
        );
        let touched = |at: usize, tile: &Tile| match kind {
            b'a' => true,
            b'c' => at == cursor.line && tile.columns().contains(&cursor.column),
            b'p' => at == line && tile.columns().contains(&column),
            b'q' => at == line && tile.columns().contains(&column) && tile.depth == command.depth,
            b'x' => tile.columns().contains(&column),
            b'y' => at == line,
            b'z' => tile.depth == command.depth,
            _ => false,
        };
        let (history, alternate) = (self.grid.history(), self.modes.contains(Modes::ALTERNATE));
        let hit: HashSet<u64> = (if kind == b'z' { 0 } else { history }..self.grid.total())
            .flat_map(|index| {
                self.grid
                    .absolute(index)
                    .tiles()
                    .iter()
                    .filter(move |tile| !tile.fragile && touched(index.wrapping_sub(history), tile))
                    .map(|tile| tile.picture.serial)
            })
            .chain(
                self.relatives_in(&(history..self.grid.total()))
                    .iter()
                    .filter(|(at, tile)| touched(*at, tile))
                    .map(|(_, tile)| tile.picture.serial),
            )
            .chain(
                self.graphics
                    .relatives
                    .iter()
                    .filter(|held| {
                        kind == b'z'
                            && held.alternate == alternate
                            && held.spot.depth == command.depth
                    })
                    .map(|held| held.spot.picture.serial),
            )
            .collect();
        let named = |image: u32| match kind {
            b'i' | b'n' => id != 0 && image == id,
            b'r' => image != 0 && (command.x..=command.y).contains(&image),
            _ => false,
        };
        let chosen = |image: u32, placement: u32| {
            named(image) && (command.placement == 0 || placement == command.placement)
        };
        let doomed = |serial: u64, image: u32, placement: u32| {
            hit.contains(&serial) || chosen(image, placement)
        };
        self.graphics
            .virtuals
            .retain(|held| !chosen(held.image, held.placement));
        let freed: HashSet<u32> = if command.delete.is_ascii_uppercase() {
            self.grid
                .rows()
                .chain(self.inactive.rows())
                .flat_map(Row::tiles)
                .filter(|tile| doomed(tile.picture.serial, tile.image, tile.placement))
                .map(|tile| tile.image)
                .chain(
                    self.graphics
                        .relatives
                        .iter()
                        .map(|held| &held.spot)
                        .filter(|spot| doomed(spot.picture.serial, spot.image, spot.placement))
                        .map(|spot| spot.image),
                )
                .chain(
                    self.graphics
                        .images
                        .keys()
                        .copied()
                        .filter(|&image| named(image)),
                )
                .collect()
        } else {
            HashSet::new()
        };
        self.strip(|tile| doomed(tile.picture.serial, tile.image, tile.placement));
        self.graphics.relatives.retain(|held| {
            !doomed(
                held.spot.picture.serial,
                held.spot.image,
                held.spot.placement,
            )
        });
        self.free(freed);
        self.prune();
    }

    pub(super) fn free(&mut self, mut freed: HashSet<u32>) {
        if freed.is_empty() {
            return;
        }
        for image in self
            .grid
            .rows()
            .chain(self.inactive.rows())
            .flat_map(Row::tiles)
            .map(|tile| tile.image)
            .chain(self.graphics.virtuals.iter().map(|held| held.image))
            .chain(self.graphics.relatives.iter().map(|held| held.spot.image))
        {
            freed.remove(&image);
        }
        self.graphics
            .images
            .retain(|image, _| !freed.contains(image));
        self.graphics.order.retain(|image| !freed.contains(image));
        self.graphics
            .numbers
            .retain(|_, image| !freed.contains(image));
        self.graphics
            .animations
            .retain(|image, _| !freed.contains(image));
        self.graphics
            .showings
            .retain(|image, _| !freed.contains(image));
    }

    pub(super) fn strip(&mut self, doomed: impl Fn(&Tile) -> bool) {
        for row in self.grid.rows_mut().chain(self.inactive.rows_mut()) {
            row.retain_tiles(|tile| !doomed(tile));
        }
        self.damage.full = true;
    }
}
