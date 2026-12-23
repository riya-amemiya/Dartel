use std::cell::RefCell;
use std::rc::Rc;

use crate::gpu::{ATLAS_SIZE, Graphics, MASK};

struct Patch {
    origin: [u32; 2],
    size: [u32; 2],
    pixels: Vec<u8>,
}

struct Sheet {
    pen: [u32; 2],
    shelf: u32,
    height: u32,
    patches: Vec<Patch>,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet {
            pen: [0; 2],
            shelf: 0,
            height: ATLAS_SIZE,
            patches: Vec::new(),
        }
    }
}

impl Sheet {
    fn place(&mut self, size: [u32; 2], pixels: Vec<u8>, limit: u32) -> Option<[u16; 2]> {
        if self.pen[0] + size[0] > ATLAS_SIZE {
            self.pen = [0, self.pen[1] + self.shelf];
            self.shelf = 0;
        }
        let bottom = self.pen[1] + size[1];
        if bottom > self.height {
            let height = bottom.next_multiple_of(ATLAS_SIZE);
            if height > limit {
                return None;
            }
            self.height = height;
        }
        self.patches.push(Patch {
            origin: self.pen,
            size,
            pixels,
        });
        let origin = [self.pen[0] as u16, self.pen[1] as u16];
        self.pen[0] += size[0];
        self.shelf = self.shelf.max(size[1]);
        Some(origin)
    }
}

struct Sheets {
    masks: Sheet,
    colors: Sheet,
    limit: u32,
    generation: u64,
    cleared: bool,
}

#[derive(Clone)]
pub struct Atlas(Rc<RefCell<Sheets>>);

impl Default for Atlas {
    fn default() -> Atlas {
        Atlas(Rc::new(RefCell::new(Sheets {
            masks: Sheet::default(),
            colors: Sheet::default(),
            limit: ATLAS_SIZE,
            generation: 0,
            cleared: false,
        })))
    }
}

impl Atlas {
    pub(crate) fn clear(&self) {
        let mut sheets = self.0.borrow_mut();
        sheets.masks = Sheet::default();
        sheets.colors = Sheet::default();
        sheets.generation += 1;
        sheets.cleared = true;
    }

    pub(crate) fn generation(&self) -> u64 {
        self.0.borrow().generation
    }

    pub(crate) fn limit(&self, limit: u32) {
        self.0.borrow_mut().limit = limit;
    }

    pub(crate) fn flush(&self, graphics: &Graphics) {
        let sheets = &mut *self.0.borrow_mut();
        graphics.reserve(
            [sheets.masks.height, sheets.colors.height],
            !sheets.colors.patches.is_empty(),
            std::mem::take(&mut sheets.cleared),
        );
        for patch in sheets.masks.patches.drain(..) {
            graphics.upload_mask(patch.origin, patch.size, &patch.pixels);
        }
        for patch in sheets.colors.patches.drain(..) {
            graphics.upload_color(patch.origin, patch.size, &patch.pixels);
        }
    }

    pub(crate) fn mask(&self, size: [u32; 2], alpha: Vec<u8>) -> Option<[u16; 2]> {
        let sheets = &mut *self.0.borrow_mut();
        let [x, y] = sheets.masks.place(size, alpha, sheets.limit)?;
        Some([x | MASK, y])
    }

    pub(crate) fn place(&self, size: [u32; 2], pixels: Vec<u8>, colored: bool) -> Option<[u16; 2]> {
        if colored {
            let sheets = &mut *self.0.borrow_mut();
            sheets.colors.place(size, pixels, sheets.limit)
        } else {
            self.mask(size, pixels)
        }
    }
}
