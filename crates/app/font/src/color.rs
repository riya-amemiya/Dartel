use std::cmp::Ordering;

use super::be;
use super::mask::{Mask, Placement, bounds};
use super::outline::Path;

const FOREGROUND: [u8; 4] = [128, 128, 128, 255];

struct Palette<'a> {
    cpal: &'a [u8],
    entries: u16,
    offset: usize,
}

impl Palette<'_> {
    fn read(cpal: &[u8]) -> Option<Palette<'_>> {
        if be::u16(cpal, 4).unwrap_or(0) == 0 {
            return None;
        }
        be::u16(cpal, 0)?;
        let entries = be::u16(cpal, 2)?;
        let records = be::u32(cpal, 8)? as usize;
        let first = usize::from(be::u16(cpal, 12)?);
        Some(Palette {
            cpal,
            entries,
            offset: records + first * 4,
        })
    }

    fn color(&self, index: u16) -> [u8; 4] {
        if index >= self.entries {
            return [0; 4];
        }
        let at = self.offset + usize::from(index) * 4;
        let byte = |shift| be::u8(self.cpal, at + shift).unwrap_or(0);
        [byte(2), byte(1), byte(0), byte(3)]
    }
}

fn layers(colr: &[u8], glyph: u16) -> Option<(usize, u16)> {
    let count = usize::from(be::u16(colr, 2)?);
    let base = be::u32(colr, 4)? as usize;
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        let record = base + middle * 6;
        match glyph.cmp(&be::u16(colr, record)?) {
            Ordering::Less => high = middle,
            Ordering::Greater => low = middle + 1,
            Ordering::Equal => {
                let first = usize::from(be::u16(colr, record + 2)?);
                let offset = be::u32(colr, 8)? as usize + first * 4;
                return Some((offset, be::u16(colr, record + 4)?));
            }
        }
    }
    None
}

fn blit(
    mask: &[u8],
    placement: Placement,
    at: [i32; 2],
    color: [u8; 4],
    target: &mut [u8],
    size: [u32; 2],
) {
    let [width, height] = [placement.width as usize, placement.height as usize];
    let [target_width, target_height] = size.map(|side| side as usize);
    if width == 0 || height == 0 || target_width == 0 || target_height == 0 {
        return;
    }
    let source = at.map(|offset| {
        if offset < 0 {
            offset.unsigned_abs() as usize
        } else {
            0
        }
    });
    if source[0] >= width || source[1] >= height {
        return;
    }
    let destination = at.map(|offset| usize::try_from(offset).unwrap_or(0));
    if destination[0] >= target_width || destination[1] >= target_height {
        return;
    }
    let end_x = width.min(target_width - destination[0] + source[0]);
    let end_y = height.min(target_height - destination[1] + source[1]);
    let alpha = u32::from(color[3]);
    for (row, y) in (source[1]..end_y).enumerate() {
        let line = &mask[y * width..][source[0]..end_x];
        let start = ((destination[1] + row) * target_width + destination[0]) * 4;
        let pixels = target[start..start + line.len() * 4].as_chunks_mut::<4>().0;
        for (pixel, &coverage) in pixels.iter_mut().zip(line) {
            let a = (u32::from(coverage) * alpha) >> 8;
            if a >= 255 {
                *pixel = [color[0], color[1], color[2], 255];
            } else if a != 0 {
                let inverse = 255 - a;
                for channel in 0..3 {
                    pixel[channel] = ((inverse * u32::from(pixel[channel])
                        + a * u32::from(color[channel]))
                        >> 8) as u8;
                }
                pixel[3] = ((inverse * u32::from(pixel[3]) + a * 255) >> 8) as u8;
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Layers {
    path: Path,
    ends: Vec<(usize, usize, Option<u16>)>,
    coverage: Vec<u8>,
}

impl Layers {
    pub(crate) fn render(
        &mut self,
        [colr, cpal]: [&[u8]; 2],
        glyph: u16,
        mask: &mut Mask,
        mut draw: impl FnMut(u16, &mut Path) -> Option<()>,
    ) -> Option<(Placement, Vec<u8>)> {
        let (offset, count) = layers(colr, glyph)?;
        self.path.clear();
        self.ends.clear();
        for layer in 0..usize::from(count) {
            let record = offset + layer * 4;
            let glyph = be::u16(colr, record)?;
            let entry = be::u16(colr, record + 2)?;
            draw(glyph, &mut self.path)?;
            self.path.end();
            self.ends.push((
                self.path.verbs.len(),
                self.path.points.len(),
                (entry != 0xFFFF).then_some(entry),
            ));
        }
        let palette = Palette::read(cpal);
        let [low, high] = bounds(&self.path.points);
        let left = low[0].floor() as i32;
        let bottom = low[1].ceil() as i32;
        let size = [
            (high[0] - low[0]).ceil() as u32,
            (high[1] - low[1]).ceil() as u32,
        ];
        let top = size[1] as i32 + bottom;
        let mut pixels = vec![0; size[0] as usize * size[1] as usize * 4];
        let (mut verbs, mut points) = (0, 0);
        for &(verb_end, point_end, entry) in &self.ends {
            let placement = mask.render(
                &self.path.verbs[verbs..verb_end],
                &self.path.points[points..point_end],
                &mut self.coverage,
            );
            (verbs, points) = (verb_end, point_end);
            let paint = entry
                .and_then(|index| palette.as_ref().map(|palette| palette.color(index)))
                .unwrap_or(FOREGROUND);
            blit(
                &self.coverage,
                placement,
                [
                    placement.left.wrapping_sub(left),
                    top.wrapping_sub(placement.top),
                ],
                paint,
                &mut pixels,
                size,
            );
        }
        Some((
            Placement {
                left,
                top,
                width: size[0],
                height: size[1],
            },
            pixels,
        ))
    }
}
