use std::sync::Arc;

use dartel_image::{Image, MAX_SIDE};
use dartel_inflate as inflate;
use dartel_png as png;

use super::{Command, MAX_INFLATED, QUOTA};
use crate::Term;

pub(super) fn load(command: &Command, bytes: Option<Vec<u8>>) -> Result<Image, &'static str> {
    if command.medium != b'd' {
        return Err("EINVAL:only direct transmission is supported");
    }
    let sized = (1..=MAX_SIDE).contains(&command.width) && (1..=MAX_SIDE).contains(&command.height);
    let area = command.width as usize * command.height as usize;
    let limit = match command.format {
        24 if sized => area * 3,
        32 if sized => area * 4,
        24 | 32 => return Err("EINVAL:the image size is missing or too large"),
        100 => MAX_INFLATED,
        _ => return Err("EINVAL:unsupported image format"),
    };
    let bytes = bytes.ok_or("EINVAL:the payload is not base64")?;
    let bytes = if command.compression == b'z' {
        inflate::zlib(&bytes, limit).ok_or("EINVAL:the payload is not zlib data")?
    } else {
        bytes
    };
    match command.format {
        24 => Image::from_rgb(command.width, command.height, &bytes),
        32 => Image::from_rgba(command.width, command.height, bytes),
        _ => png::decode(&bytes),
    }
    .ok_or("EINVAL:the image data is malformed")
}

impl Term {
    pub(super) fn transmit(&mut self, command: &Command, bytes: Option<Vec<u8>>) {
        let image = match load(command, bytes) {
            Ok(image) => Arc::new(image),
            Err(message) => {
                self.answer(command, command.id, Err(message));
                return;
            }
        };
        if command.action == b'q' {
            self.answer(command, command.id, Ok(()));
            return;
        }
        let id = self.store(command, &image);
        let result = if command.action == b'T' {
            self.place(command, id, &image)
        } else {
            Ok(())
        };
        self.answer(command, id, result);
    }

    fn store(&mut self, command: &Command, image: &Arc<Image>) -> u32 {
        let id = if command.number == 0 {
            command.id
        } else {
            self.graphics.assign()
        };
        if id == 0 {
            return 0;
        }
        self.forget(id);
        if command.number != 0 {
            self.graphics.numbers.insert(command.number, id);
        }
        self.graphics.images.insert(id, Arc::clone(image));
        self.graphics.order.push_back(id);
        self.damage.full |= self.graphics.trim_images(QUOTA);
        id
    }

    fn forget(&mut self, id: u32) {
        if self.graphics.images.remove(&id).is_some() {
            self.graphics.order.retain(|&held| held != id);
            self.graphics.numbers.retain(|_, held| *held != id);
            self.graphics.animations.remove(&id);
            self.graphics.showings.remove(&id);
            self.graphics.virtuals.retain(|held| held.image != id);
            self.strip(|tile| tile.image == id);
        }
    }
}
