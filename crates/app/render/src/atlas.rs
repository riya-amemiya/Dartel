use crate::gpu::{ATLAS_SIZE, Gpu};

struct Patch {
    origin: [u32; 2],
    size: [u32; 2],
    pixels: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct Atlas {
    pen: [u32; 2],
    shelf: u32,
    patches: Vec<Patch>,
}

impl Atlas {
    pub(crate) fn clear(&mut self) {
        self.pen = [0; 2];
        self.shelf = 0;
        self.patches.clear();
    }

    pub(crate) fn flush(&mut self, gpu: &Gpu) {
        for patch in self.patches.drain(..) {
            gpu.upload(patch.origin, patch.size, &patch.pixels);
        }
    }

    pub(crate) fn place(&mut self, size: [u32; 2], pixels: Vec<u8>) -> Option<[u16; 2]> {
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
