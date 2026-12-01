use swash::scale::image::Content;
use swash::scale::{Render, Source, StrikeWith};
use swash::zeno::Format;

use super::{Fonts, Raster};

fn premultiplied(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        for channel in 0..3 {
            pixel[channel] = (u16::from(pixel[channel]) * u16::from(pixel[3]) / 255) as u8;
        }
    }
    pixels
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
        let font = self.faces[index].font();
        let advance = font
            .glyph_metrics(&[])
            .scale(self.size)
            .advance_width(glyph);
        let image = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ])
        .format(Format::Alpha)
        .render(
            &mut self
                .context
                .builder(font)
                .size(self.size)
                .hint(false)
                .build(),
            glyph,
        )?;
        Some(Raster {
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
        })
    }
}
