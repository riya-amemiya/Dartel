use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};

use dartel_image::Image;

use super::{Animation, Command, DEFAULT_CELL, Graphics};

impl Default for Graphics {
    fn default() -> Graphics {
        Graphics::new(DEFAULT_CELL)
    }
}

impl Graphics {
    pub(crate) fn new(cell: [u16; 2]) -> Graphics {
        Graphics {
            cell,
            images: HashMap::new(),
            order: VecDeque::new(),
            numbers: HashMap::new(),
            animations: HashMap::new(),
            showings: HashMap::new(),
            virtuals: Vec::new(),
            relatives: Vec::new(),
            upload: None,
            pending: None,
            decode: None,
            placed: Vec::new(),
            serial: 0,
            assigned: 0,
            sealed: false,
        }
    }

    pub(crate) fn sealed(cell: [u16; 2]) -> Graphics {
        Graphics {
            sealed: true,
            ..Graphics::new(cell)
        }
    }

    pub(super) fn admit(&self, command: Command) -> Command {
        Command {
            medium: if self.sealed && command.medium != b'd' {
                0
            } else {
                command.medium
            },
            ..command
        }
    }

    pub(crate) fn cell(&self) -> [u16; 2] {
        self.cell
    }

    pub(super) fn assign(&mut self) -> u32 {
        loop {
            self.assigned = self
                .assigned
                .checked_sub(1)
                .filter(|&id| id != 0)
                .unwrap_or(u32::MAX);
            if !self.images.contains_key(&self.assigned) {
                return self.assigned;
            }
        }
    }

    pub(super) fn trim_images(&mut self, quota: usize) -> bool {
        let count = self.virtuals.len();
        while self.order.len() > 1
            && self
                .images
                .values()
                .map(|image| image.pixels.len())
                .chain(self.animations.values().map(Animation::bytes))
                .sum::<usize>()
                > quota
        {
            for oldest in self.order.drain(..1) {
                self.images.remove(&oldest);
                self.animations.remove(&oldest);
                self.showings.remove(&oldest);
                self.numbers.retain(|_, held| *held != oldest);
                self.virtuals.retain(|held| held.image != oldest);
            }
        }
        self.virtuals.len() != count
    }

    pub(super) fn frame(&self, id: u32, index: usize) -> Option<Arc<Image>> {
        match index.checked_sub(1) {
            None => self.images.get(&id).cloned(),
            Some(extra) => self
                .animations
                .get(&id)?
                .frames
                .get(extra)
                .map(|frame| Arc::clone(&frame.image)),
        }
    }

    pub(super) fn current(&self, id: u32) -> Option<Arc<Image>> {
        self.frame(
            id,
            self.animations
                .get(&id)
                .map_or(0, |animation| animation.current),
        )
    }

    pub(super) fn replace(&mut self, id: u32, index: usize, image: Image) {
        let animation = self.animations.entry(id).or_insert_with(Animation::new);
        animation.stale |= animation.current == index;
        match index.checked_sub(1) {
            None => {
                self.images.insert(id, Arc::new(image));
            }
            Some(extra) => animation.frames[extra].image = Arc::new(image),
        }
    }

    pub(super) fn trim_pictures(&mut self, quota: usize) -> Vec<u64> {
        self.placed.retain(|held| held.strong_count() > 0);
        let mut dropped = Vec::new();
        while self.placed.len() > 1
            && self
                .placed
                .iter()
                .filter_map(Weak::upgrade)
                .map(|held| held.pixels.len())
                .sum::<usize>()
                > quota
        {
            dropped.extend(self.placed.remove(0).upgrade().map(|oldest| oldest.serial));
        }
        dropped
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use dartel_image::Image;

    use super::super::{Animation, Frame, Graphics, Picture};

    fn animate(graphics: &mut Graphics, id: u32, bytes: usize) {
        let mut animation = Animation::new();
        animation.frames.push(Frame {
            image: Arc::new(Image {
                width: 1,
                height: 1,
                pixels: vec![0; bytes],
            }),
            gap: 40,
        });
        graphics.animations.insert(id, animation);
    }

    fn keep(graphics: &mut Graphics, id: u32, bytes: usize) {
        graphics.images.insert(
            id,
            Arc::new(Image {
                width: 1,
                height: 1,
                pixels: vec![0; bytes],
            }),
        );
        graphics.order.push_back(id);
    }

    fn pictures(count: u64) -> Vec<Arc<Picture>> {
        (1..=count)
            .map(|serial| {
                Arc::new(Picture {
                    serial,
                    width: 1,
                    height: 2,
                    pixels: vec![0; 8],
                })
            })
            .collect()
    }

    #[test]
    fn assigned_ids_count_down_from_the_largest() {
        let mut graphics = Graphics::default();
        assert_eq!(
            [graphics.assign(), graphics.assign()],
            [u32::MAX, u32::MAX - 1]
        );
    }

    #[test]
    fn assigned_ids_skip_stored_images() {
        let mut graphics = Graphics::default();
        keep(&mut graphics, u32::MAX, 4);
        assert_eq!(graphics.assign(), u32::MAX - 1);
    }

    #[test]
    fn assigned_ids_start_over_instead_of_reaching_zero() {
        let mut graphics = Graphics {
            assigned: 1,
            ..Graphics::default()
        };
        assert_eq!(graphics.assign(), u32::MAX);
    }

    #[test]
    fn oldest_images_are_dropped_over_the_quota() {
        let mut graphics = Graphics::default();
        keep(&mut graphics, 1, 8);
        keep(&mut graphics, 2, 8);
        keep(&mut graphics, 3, 8);
        graphics.numbers.insert(9, 1);
        graphics.trim_images(16);
        assert_eq!(graphics.order, [2, 3]);
        assert!(!graphics.images.contains_key(&1));
        assert!(graphics.numbers.is_empty());
    }

    #[test]
    fn images_within_the_quota_are_kept() {
        let mut graphics = Graphics::default();
        keep(&mut graphics, 1, 8);
        keep(&mut graphics, 2, 8);
        graphics.trim_images(16);
        assert_eq!(graphics.order, [1, 2]);
    }

    #[test]
    fn animation_frames_count_against_the_quota() {
        let mut graphics = Graphics::default();
        keep(&mut graphics, 1, 8);
        keep(&mut graphics, 2, 4);
        animate(&mut graphics, 2, 8);
        graphics.trim_images(16);
        assert_eq!(graphics.order, [2]);
    }

    #[test]
    fn dropped_image_takes_its_frames_along() {
        let mut graphics = Graphics::default();
        keep(&mut graphics, 1, 4);
        animate(&mut graphics, 1, 8);
        keep(&mut graphics, 2, 8);
        graphics.trim_images(16);
        assert!(graphics.animations.is_empty());
    }

    #[test]
    fn newest_image_is_kept_even_over_the_quota() {
        let mut graphics = Graphics::default();
        keep(&mut graphics, 1, 8);
        graphics.trim_images(4);
        assert_eq!(graphics.order, [1]);
    }

    #[test]
    fn oldest_pictures_are_reported_over_the_quota() {
        let mut graphics = Graphics::default();
        let held = pictures(3);
        graphics.placed = held.iter().map(Arc::downgrade).collect();
        assert_eq!(graphics.trim_pictures(16), [1]);
    }

    #[test]
    fn released_pictures_do_not_count_against_the_quota() {
        let mut graphics = Graphics::default();
        let mut held = pictures(3);
        graphics.placed = held.iter().map(Arc::downgrade).collect();
        held.truncate(2);
        assert_eq!(graphics.trim_pictures(16), Vec::<u64>::new());
    }

    #[test]
    fn newest_picture_is_kept_even_over_the_quota() {
        let mut graphics = Graphics::default();
        let held = pictures(1);
        graphics.placed = held.iter().map(Arc::downgrade).collect();
        assert_eq!(graphics.trim_pictures(4), Vec::<u64>::new());
    }
}
