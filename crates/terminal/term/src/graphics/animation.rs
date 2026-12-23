use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::frames::gap;
use super::{Animation, Command, MISSING_FRAME, MISSING_IMAGE, Picture, Play};
use crate::{Row, Term};

impl Animation {
    pub(super) fn new() -> Animation {
        Animation {
            frames: Vec::new(),
            root_gap: 0,
            current: 0,
            play: Play::Stopped,
            loops: 1,
            played: 0,
            shown: None,
            stale: false,
        }
    }

    pub(super) fn count(&self) -> usize {
        self.frames.len() + 1
    }

    pub(super) fn bytes(&self) -> usize {
        self.frames
            .iter()
            .map(|frame| frame.image.pixels.len())
            .sum()
    }

    fn gap(&self, index: usize) -> Duration {
        let gap = index
            .checked_sub(1)
            .map_or(self.root_gap, |extra| self.frames[extra].gap);
        Duration::from_millis(u64::try_from(gap).unwrap_or(0))
    }

    pub(super) fn set_gap(&mut self, index: usize, gap: i64) {
        match index.checked_sub(1) {
            None => self.root_gap = gap,
            Some(extra) => self.frames[extra].gap = gap,
        }
    }

    fn next(&self) -> Option<usize> {
        if self.current + 1 < self.count() {
            return Some(self.current + 1);
        }
        (self.play == Play::Running
            && self.count() > 1
            && (self.loops == 1 || self.played + 2 < self.loops))
            .then_some(0)
    }

    fn start(&mut self, play: Play) {
        if self.play == Play::Stopped {
            self.shown = None;
        }
        self.play = play;
    }

    fn stop(&mut self) {
        self.play = Play::Stopped;
        self.played = 0;
        self.shown = None;
    }

    fn advance(&mut self, now: Instant) -> (bool, Option<Instant>) {
        if self.play == Play::Stopped {
            return (false, None);
        }
        let mut shown = self.shown.unwrap_or(now);
        let mut moved = false;
        for _ in 0..self.count() {
            let due = shown + self.gap(self.current);
            if due > now {
                break;
            }
            let Some(next) = self.next() else {
                if self.play == Play::Running {
                    self.stop();
                }
                break;
            };
            self.played += u32::from(next == 0);
            self.current = next;
            shown = if now - due < self.gap(next) { due } else { now };
            moved = true;
        }
        if self.play == Play::Stopped {
            return (moved, None);
        }
        self.shown = Some(shown);
        let gap = self.gap(self.current);
        (
            moved,
            (!gap.is_zero() && self.next().is_some()).then(|| shown + gap),
        )
    }
}

fn swap(row: &mut Row, id: u32, swaps: &[(Arc<Picture>, Arc<Picture>)]) -> bool {
    row.tiles_mut()
        .iter_mut()
        .filter(|tile| tile.image == id)
        .fold(false, |hit, tile| {
            match swaps
                .iter()
                .find(|(old, _)| Arc::ptr_eq(old, &tile.picture))
            {
                Some((_, new)) => {
                    tile.picture = Arc::clone(new);
                    true
                }
                None => hit,
            }
        })
}

impl Term {
    pub(super) fn steer(&mut self, command: &Command, id: u32) -> Result<(), &'static str> {
        if !self.graphics.images.contains_key(&id) {
            return Err(MISSING_IMAGE);
        }
        let animation = self
            .graphics
            .animations
            .entry(id)
            .or_insert_with(Animation::new);
        let (affected, current) = (command.rows as usize, command.columns as usize);
        if affected > animation.count() || current > animation.count() {
            return Err(MISSING_FRAME);
        }
        if let (Some(index), Some(gap)) = (affected.checked_sub(1), gap(command)) {
            animation.set_gap(index, gap);
        }
        if let Some(index) = current.checked_sub(1) {
            animation.current = index;
            animation.shown = None;
            animation.stale = true;
        }
        if command.height != 0 {
            animation.loops = command.height;
        }
        match command.width {
            1 => animation.stop(),
            2 => animation.start(Play::Loading),
            3 => animation.start(Play::Running),
            _ => {}
        }
        Ok(())
    }

    pub fn animate(&mut self, now: Instant) -> Option<Instant> {
        if self.graphics.animations.is_empty() {
            return None;
        }
        let visible: HashSet<u32> = (0..self.visible_lines())
            .flat_map(|line| {
                self.visible_row(line)
                    .tiles()
                    .iter()
                    .map(|tile| tile.image)
                    .chain(
                        self.placeholder_tiles(line)
                            .into_iter()
                            .map(|tile| tile.image),
                    )
            })
            .chain(
                self.relative_tiles()
                    .into_iter()
                    .map(|(_, tile)| tile.image),
            )
            .collect();
        visible
            .into_iter()
            .filter_map(|id| self.step(id, now))
            .min()
    }

    fn step(&mut self, id: u32, now: Instant) -> Option<Instant> {
        let animation = self.graphics.animations.get_mut(&id)?;
        let (moved, due) = animation.advance(now);
        if std::mem::take(&mut animation.stale) || moved {
            self.show(id);
        }
        due
    }

    fn show(&mut self, id: u32) {
        let Some(image) = self.graphics.current(id) else {
            return;
        };
        let Some(showings) = self.graphics.showings.get_mut(&id) else {
            return;
        };
        showings.retain(|showing| showing.picture.strong_count() > 0);
        let swaps: Vec<(Arc<Picture>, Arc<Picture>)> = showings
            .iter_mut()
            .filter_map(|showing| {
                let old = showing.picture.upgrade()?;
                let new = Arc::new(Picture {
                    serial: old.serial,
                    width: old.width,
                    height: old.height,
                    pixels: showing.render(&image),
                });
                showing.picture = Arc::downgrade(&new);
                Some((old, new))
            })
            .collect();
        for (old, new) in &swaps {
            if let Some(held) = self
                .graphics
                .placed
                .iter_mut()
                .find(|held| held.as_ptr() == Arc::as_ptr(old))
            {
                *held = Arc::downgrade(new);
            }
        }
        for held in &mut self.graphics.virtuals {
            if let Some((_, new)) = swaps
                .iter()
                .find(|(old, _)| Arc::ptr_eq(old, &held.picture))
            {
                held.picture = Arc::clone(new);
                self.damage.full = true;
            }
        }
        for held in &mut self.graphics.relatives {
            if let Some((_, new)) = swaps
                .iter()
                .find(|(old, _)| Arc::ptr_eq(old, &held.spot.picture))
            {
                held.spot.picture = Arc::clone(new);
            }
        }
        let top = self.grid.history() - self.display_offset;
        for (index, row) in self.grid.rows_mut().enumerate() {
            if swap(row, id, &swaps)
                && let Some(dirty) = index
                    .checked_sub(top)
                    .and_then(|line| self.damage.lines.get_mut(line))
            {
                *dirty = true;
            }
        }
        for row in self.inactive.rows_mut() {
            swap(row, id, &swaps);
        }
    }
}
