use crate::gpu::{ATLAS_SIZE, Gpu, MASK};

struct Patch {
    origin: [u32; 2],
    size: [u32; 2],
    pixels: Vec<u8>,
}

#[derive(Default)]
struct Sheet {
    pen: [u32; 2],
    shelf: u32,
    patches: Vec<Patch>,
}

impl Sheet {
    fn clear(&mut self) {
        self.pen = [0; 2];
        self.shelf = 0;
        self.patches.clear();
    }

    fn place(&mut self, size: [u32; 2], pixels: Vec<u8>) -> Option<[u16; 2]> {
        if self.pen[0] + size[0] > ATLAS_SIZE {
            self.pen = [0, self.pen[1] + self.shelf];
            self.shelf = 0;
        }
        if self.pen[1] + size[1] > ATLAS_SIZE {
            return None;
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

#[derive(Default)]
pub(crate) struct Atlas {
    masks: Sheet,
    colors: Sheet,
}

impl Atlas {
    pub(crate) fn clear(&mut self) {
        self.masks.clear();
        self.colors.clear();
    }

    pub(crate) fn flush(&mut self, gpu: &mut Gpu) {
        for patch in self.masks.patches.drain(..) {
            gpu.upload_mask(patch.origin, patch.size, &patch.pixels);
        }
        for patch in self.colors.patches.drain(..) {
            gpu.upload_color(patch.origin, patch.size, &patch.pixels);
        }
    }

    pub(crate) fn mask(&mut self, size: [u32; 2], alpha: Vec<u8>) -> Option<[u16; 2]> {
        let [x, y] = self.masks.place(size, alpha)?;
        Some([x | MASK, y])
    }

    pub(crate) fn place(
        &mut self,
        size: [u32; 2],
        pixels: Vec<u8>,
        colored: bool,
    ) -> Option<[u16; 2]> {
        if colored {
            self.colors.place(size, pixels)
        } else {
            self.mask(size, pixels)
        }
    }
}
