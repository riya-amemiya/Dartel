use std::sync::Arc;

use dartel_image::Image;

use super::decode::{Job, Payload};
use super::transmit::load;
use super::{Animation, Command, DEFAULT_GAP, Frame, MISSING_FRAME, MISSING_IMAGE, QUOTA};
use crate::Term;

fn blend(below: &mut [u8], above: &[u8]) {
    for (to, from) in below
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(above.as_chunks::<4>().0)
    {
        let (over, under) = (
            u32::from(from[3]),
            u32::from(to[3]) * (255 - u32::from(from[3])),
        );
        let alpha = over * 255 + under;
        if alpha == 0 {
            *to = [0; 4];
            continue;
        }
        let [red, green, blue] = [0, 1, 2].map(|channel| {
            ((u32::from(from[channel]) * over * 255 + u32::from(to[channel]) * under) / alpha) as u8
        });
        *to = [red, green, blue, ((alpha + 127) / 255) as u8];
    }
}

fn paint(
    canvas: &mut [u8],
    width: u32,
    source: &Image,
    from: [u32; 2],
    to: [u32; 2],
    size: [u32; 2],
    overwrite: bool,
) {
    let span = size[0] as usize * 4;
    for line in 0..size[1] as usize {
        let start = ((from[1] as usize + line) * source.width as usize + from[0] as usize) * 4;
        let end = ((to[1] as usize + line) * width as usize + to[0] as usize) * 4;
        let (above, below) = (
            &source.pixels[start..start + span],
            &mut canvas[end..end + span],
        );
        if overwrite {
            below.copy_from_slice(above);
        } else {
            blend(below, above);
        }
    }
}

fn fits(at: [u32; 2], size: [u32; 2], image: &Image) -> bool {
    u64::from(at[0]) + u64::from(size[0]) <= u64::from(image.width)
        && u64::from(at[1]) + u64::from(size[1]) <= u64::from(image.height)
}

pub(super) fn gap(command: &Command) -> Option<i64> {
    (command.depth != 0).then(|| command.depth.clamp(i32::MIN.into(), i32::MAX.into()))
}

fn drawn_on(command: &Command) -> Option<usize> {
    let (edit, base) = (command.rows as usize, command.columns as usize);
    (if edit == 0 { base } else { edit }).checked_sub(1)
}

pub(super) fn painted(
    command: &Command,
    bytes: Option<Vec<u8>>,
    root: &Image,
    count: usize,
    canvas: Option<&Image>,
) -> Result<Image, &'static str> {
    let data = load(command, bytes)?;
    if command.rows as usize > count || command.columns as usize > count {
        return Err(MISSING_FRAME);
    }
    if !fits([command.x, command.y], [data.width, data.height], root) {
        return Err("EINVAL:the frame data is outside the image");
    }
    let mut canvas = match drawn_on(command) {
        None => command.offset[1]
            .to_be_bytes()
            .repeat(root.pixels.len() / 4),
        Some(_) => canvas.ok_or(MISSING_FRAME)?.pixels.clone(),
    };
    paint(
        &mut canvas,
        root.width,
        &data,
        [0, 0],
        [command.x, command.y],
        [data.width, data.height],
        command.offset[0] == 1,
    );
    Ok(Image {
        width: root.width,
        height: root.height,
        pixels: canvas,
    })
}

impl Term {
    pub(super) fn add_frame(&mut self, command: &Command, payload: Payload) {
        let id = self.target(command);
        let Some(root) = self.graphics.images.get(&id).cloned() else {
            self.answer(command, id, Err(MISSING_IMAGE));
            return;
        };
        let count = self
            .graphics
            .animations
            .get(&id)
            .map_or(1, Animation::count);
        let canvas = drawn_on(command).and_then(|index| self.graphics.frame(id, index));
        self.defer(Job::Frame {
            command: *command,
            id,
            payload,
            root,
            count,
            canvas,
        });
    }

    pub(super) fn keep_frame(
        &mut self,
        command: &Command,
        id: u32,
        root: &Image,
        image: Image,
    ) -> Result<(), &'static str> {
        if let Some(index) = (command.rows as usize).checked_sub(1) {
            if let Some(gap) = gap(command) {
                self.graphics
                    .animations
                    .entry(id)
                    .or_insert_with(Animation::new)
                    .set_gap(index, gap);
            }
            self.graphics.replace(id, index, image);
            return Ok(());
        }
        let animation = self
            .graphics
            .animations
            .entry(id)
            .or_insert_with(Animation::new);
        if root.pixels.len() + animation.bytes() + image.pixels.len() > QUOTA {
            return Err("ENOSPC:the frames of this image exceed the quota");
        }
        animation.frames.push(Frame {
            image: Arc::new(image),
            gap: gap(command).unwrap_or(DEFAULT_GAP),
        });
        self.graphics.order.retain(|&held| held != id);
        self.graphics.order.push_back(id);
        self.damage.full |= self.graphics.trim_images(QUOTA);
        Ok(())
    }

    pub(super) fn compose_frames(
        &mut self,
        command: &Command,
        id: u32,
    ) -> Result<(), &'static str> {
        let root = self
            .graphics
            .images
            .get(&id)
            .cloned()
            .ok_or(MISSING_IMAGE)?;
        let (source, target) = (command.rows as usize, command.columns as usize);
        let [above, below] = [source, target].map(|number| {
            number
                .checked_sub(1)
                .and_then(|index| self.graphics.frame(id, index))
        });
        let (Some(above), Some(below)) = (above, below) else {
            return Err(MISSING_FRAME);
        };
        let size = [
            if command.w == 0 {
                root.width
            } else {
                command.w
            },
            if command.h == 0 {
                root.height
            } else {
                command.h
            },
        ];
        let to = [command.x, command.y];
        if !fits(command.offset, size, &root) || !fits(to, size, &root) {
            return Err("EINVAL:the rectangle is outside the image");
        }
        if source == target
            && (0..2).all(|axis| {
                command.offset[axis] < to[axis] + size[axis]
                    && to[axis] < command.offset[axis] + size[axis]
            })
        {
            return Err("EINVAL:the rectangles overlap");
        }
        let mut pixels = below.pixels.clone();
        paint(
            &mut pixels,
            root.width,
            &above,
            command.offset,
            to,
            size,
            command.stay,
        );
        self.graphics.replace(
            id,
            target - 1,
            Image {
                width: root.width,
                height: root.height,
                pixels,
            },
        );
        Ok(())
    }
}
