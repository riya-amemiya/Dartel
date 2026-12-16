use swash::scale::image::Content;
use swash::scale::{Render, Source, StrikeWith};
use swash::zeno::Format;

use super::color::Layers;
use super::face::Tag;
use super::mask::{Mask, Placement};
use super::outline::Path;
use super::{Face, Fonts, Raster, cff, glyf};

#[derive(Default)]
pub(super) struct Canvas {
    path: Path,
    mask: Mask,
    coverage: Vec<u8>,
    layers: Layers,
}

fn premultiplied(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        for channel in 0..3 {
            pixel[channel] = (u16::from(pixel[channel]) * u16::from(pixel[3]) / 255) as u8;
        }
    }
    pixels
}

fn outline(face: &Face, glyph: u16, size: f32, path: &mut Path) -> Option<()> {
    let data = face.bytes();
    let tables = &face.tables;
    tables.table(data, Tag::Head)?;
    tables.table(data, Tag::Hhea)?;
    tables.table(data, Tag::Hmtx)?;
    if tables.table(data, Tag::Glyf).is_some() && tables.table(data, Tag::Loca).is_some() {
        glyf::outline(data, tables, glyph, size, path)
    } else {
        cff::outline(data, tables, glyph, size, path)
    }
}

fn bitmaps(face: &Face) -> bool {
    let data = face.bytes();
    let has = |tag| face.tables.table(data, tag).is_some();
    has(Tag::Sbix) || (has(Tag::Cblc) && has(Tag::Cbdt))
}

fn raster(placement: Placement, advance: f32, colored: bool, pixels: Vec<u8>) -> Raster {
    Raster {
        left: placement.left,
        top: placement.top,
        width: placement.width,
        height: placement.height,
        advance,
        colored,
        pixels,
    }
}

impl Fonts {
    pub fn rasterize(&mut self, c: char, style: usize) -> Option<Raster> {
        if matches!(c, '\u{FE00}'..='\u{FE0F}') {
            return None;
        }
        let (index, glyph) = self.resolve(c, style)?;
        self.render(index, glyph)
    }

    pub fn rasterize_glyph(&mut self, glyph: u16, face: usize) -> Option<Raster> {
        self.render(face, glyph)
    }

    fn render(&mut self, index: usize, glyph: u16) -> Option<Raster> {
        let Fonts {
            faces,
            canvas,
            context,
            size,
            ..
        } = self;
        let face = &faces[index];
        let size = *size;
        let advance = face.advance(glyph, size);
        let data = face.bytes();
        if let (Some(colr), Some(cpal)) = (
            face.tables.table(data, Tag::Colr),
            face.tables.table(data, Tag::Cpal),
        ) && let Some((placement, pixels)) =
            canvas
                .layers
                .render([colr, cpal], glyph, &mut canvas.mask, |layer, path| {
                    outline(face, layer, size, path)
                })
        {
            return Some(raster(placement, advance, true, premultiplied(pixels)));
        }
        if bitmaps(face)
            && let Some(image) = Render::new(&[Source::ColorBitmap(StrikeWith::BestFit)])
                .format(Format::Alpha)
                .render(
                    &mut context.builder(face.font()).size(size).hint(false).build(),
                    glyph,
                )
        {
            return Some(Raster {
                left: image.placement.left,
                top: image.placement.top,
                width: image.placement.width,
                height: image.placement.height,
                advance,
                colored: image.content == Content::Color,
                pixels: match image.content {
                    Content::Color => premultiplied(image.data),
                    Content::Mask | Content::SubpixelMask => {
                        image.data.iter().flat_map(|&alpha| [alpha; 4]).collect()
                    }
                },
            });
        }
        canvas.path.clear();
        outline(face, glyph, size, &mut canvas.path)?;
        canvas.path.end();
        let placement = canvas.mask.render(
            &canvas.path.verbs,
            &canvas.path.points,
            &mut canvas.coverage,
        );
        Some(raster(
            placement,
            advance,
            false,
            canvas
                .coverage
                .iter()
                .flat_map(|&alpha| [alpha; 4])
                .collect(),
        ))
    }
}
