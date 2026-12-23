use std::collections::{HashMap, HashSet};
use std::iter;
use std::ops::Range;

use super::{Command, Relative, Tile};
use crate::{Modes, Row, Term};

const DEPTH_LIMIT: usize = 8;

impl Relative {
    fn serial(&self) -> u64 {
        self.spot.picture.serial
    }

    fn tiles(
        &self,
        [line, column]: [i64; 2],
        lines: usize,
        cols: usize,
    ) -> impl Iterator<Item = (usize, Tile)> {
        let cell = i64::from(self.spot.cell[0]);
        let start = column * cell + i64::from(self.spot.left);
        let from = start.max(0);
        let width = (start + i64::from(self.spot.picture.width)).min(cols as i64 * cell) - from;
        (0..self.spot.rows)
            .filter(move |_| width > 0)
            .filter_map(move |index| {
                Some((
                    usize::try_from(line + i64::from(index))
                        .ok()
                        .filter(|&line| line < lines)?,
                    self.spot
                        .tile(index, from as u32, (from - start) as u32, width as u32),
                ))
            })
    }
}

fn follow<'a>(
    relatives: impl Iterator<Item = &'a Relative>,
    mut reach: impl FnMut(&Relative) -> bool,
) {
    let mut waiting: Vec<&Relative> = relatives.collect();
    loop {
        let count = waiting.len();
        waiting.retain(|held| !reach(held));
        if waiting.len() == count {
            return;
        }
    }
}

impl Term {
    #[inline]
    #[must_use]
    pub fn has_relative_placements(&self) -> bool {
        !self.graphics.relatives.is_empty()
    }

    #[must_use]
    pub fn relative_tiles(&self) -> Vec<(usize, Tile)> {
        let first = self.grid.history() - self.display_offset;
        self.relatives_in(&(first..first + self.visible_lines()))
    }

    fn relatives(&self) -> impl Iterator<Item = &Relative> {
        let alternate = self.modes.contains(Modes::ALTERNATE);
        self.graphics
            .relatives
            .iter()
            .filter(move |held| held.alternate == alternate)
    }

    pub(super) fn relatives_in(&self, rows: &Range<usize>) -> Vec<(usize, Tile)> {
        if self.graphics.relatives.is_empty() {
            return Vec::new();
        }
        let origins = self.origins(rows);
        self.relatives()
            .filter_map(|held| Some((held, *origins.get(&held.serial())?)))
            .flat_map(|(held, origin)| held.tiles(origin, rows.len(), self.cols()))
            .collect()
    }

    fn origins(&self, rows: &Range<usize>) -> HashMap<u64, [i64; 2]> {
        let parents: HashSet<u64> = self.relatives().map(|held| held.parent).collect();
        let reach = self
            .relatives()
            .map(|held| held.shift[1].unsigned_abs() as usize + held.spot.rows as usize)
            .sum::<usize>();
        let mut origins = HashMap::new();
        for index in rows.start.saturating_sub(reach)..(rows.end + reach).min(self.grid.total()) {
            for tile in self.grid.absolute(index).tiles() {
                if parents.contains(&tile.picture.serial) {
                    origins.entry(tile.picture.serial).or_insert([
                        index as i64
                            - rows.start as i64
                            - i64::from(tile.y.div_ceil(u32::from(tile.cell[1]))),
                        i64::from(tile.column),
                    ]);
                }
            }
        }
        if self
            .graphics
            .virtuals
            .iter()
            .any(|held| parents.contains(&held.picture.serial))
        {
            for (line, index) in rows.clone().enumerate() {
                for tile in self.seated(self.grid.absolute(index)) {
                    let column = i64::from(tile.column);
                    origins
                        .entry(tile.picture.serial)
                        .and_modify(|origin| origin[1] = origin[1].min(column))
                        .or_insert([line as i64, column]);
                }
            }
        }
        follow(self.relatives(), |held| {
            let Some(&[line, column]) = origins.get(&held.parent) else {
                return false;
            };
            origins.insert(
                held.serial(),
                [
                    line + i64::from(held.shift[1]),
                    column + i64::from(held.shift[0]),
                ],
            );
            true
        });
        origins
    }

    pub(super) fn replaced(&self, command: &Command, id: u32) -> Option<u64> {
        if id == 0
            || command.placement == 0
            || (command.parent == 0 && self.graphics.relatives.is_empty())
        {
            return None;
        }
        let same = |image: u32, placement: u32| image == id && placement == command.placement;
        self.grid
            .rows()
            .chain(self.inactive.rows())
            .flat_map(Row::tiles)
            .find(|tile| same(tile.image, tile.placement))
            .map(|tile| tile.picture.serial)
            .or_else(|| {
                self.graphics
                    .virtuals
                    .iter()
                    .find(|held| same(held.image, held.placement))
                    .map(|held| held.picture.serial)
            })
            .or_else(|| {
                self.graphics
                    .relatives
                    .iter()
                    .find(|held| same(held.spot.image, held.spot.placement))
                    .map(Relative::serial)
            })
    }

    pub(super) fn parent(
        &self,
        command: &Command,
        replaced: Option<u64>,
    ) -> Result<u64, &'static str> {
        let named = |image: u32, placement: u32| {
            image == command.parent
                && (command.parent_placement == 0 || placement == command.parent_placement)
        };
        let parent = self
            .grid
            .rows()
            .flat_map(Row::tiles)
            .filter(|tile| named(tile.image, tile.placement))
            .map(|tile| tile.picture.serial)
            .chain(
                self.graphics
                    .virtuals
                    .iter()
                    .filter(|held| named(held.image, held.placement))
                    .map(|held| held.picture.serial),
            )
            .chain(
                self.relatives()
                    .filter(|held| named(held.spot.image, held.spot.placement))
                    .map(Relative::serial),
            )
            .min()
            .ok_or("ENOPARENT:no placement with these parent ids")?;
        if replaced == Some(parent) {
            return Err("EINVAL:a placement cannot be its own parent");
        }
        let ancestors = iter::successors(Some(parent), |&serial| {
            self.relatives()
                .find(|held| held.serial() == serial)
                .map(|held| held.parent)
        });
        for (links, ancestor) in ancestors.enumerate() {
            if replaced == Some(ancestor) {
                return Err("ECYCLE:the parent is a descendant of this placement");
            }
            if links == DEPTH_LIMIT {
                return Err("ETOODEEP:too many levels of relative placements");
            }
        }
        Ok(parent)
    }

    pub(super) fn prune(&mut self) {
        if self.graphics.relatives.is_empty() {
            return;
        }
        let mut alive: HashSet<u64> = self
            .grid
            .rows()
            .chain(self.inactive.rows())
            .flat_map(Row::tiles)
            .map(|tile| tile.picture.serial)
            .chain(
                self.graphics
                    .virtuals
                    .iter()
                    .map(|held| held.picture.serial),
            )
            .collect();
        follow(self.graphics.relatives.iter(), |held| {
            alive.contains(&held.parent) && alive.insert(held.serial())
        });
        let orphans = self
            .graphics
            .relatives
            .extract_if(.., |held| !alive.contains(&held.serial()))
            .map(|held| held.spot.image)
            .collect();
        self.free(orphans);
    }

    pub(crate) fn clear_relatives(&mut self) {
        let shown: HashSet<u64> = self
            .relatives_in(&(self.grid.history()..self.grid.total()))
            .iter()
            .map(|(_, tile)| tile.picture.serial)
            .collect();
        self.graphics
            .relatives
            .retain(|held| !shown.contains(&held.serial()));
    }
}
