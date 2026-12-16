use super::bitmap::Bitmaps;
use super::color::Layers;
use super::face::{Tables, Tag};
use super::mask::{Mask, Placement};
use super::outline::Path;
use super::{Fonts, Raster, cff, glyf};

#[derive(Default)]
pub(super) struct Canvas {
    path: Path,
    mask: Mask,
    coverage: Vec<u8>,
    layers: Layers,
    bitmaps: Bitmaps,
}

fn premultiplied(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        for channel in 0..3 {
            pixel[channel] = (u16::from(pixel[channel]) * u16::from(pixel[3]) / 255) as u8;
        }
    }
    pixels
}

fn outline(data: &[u8], tables: &Tables, glyph: u16, size: f32, path: &mut Path) -> Option<()> {
    tables.table(data, Tag::Head)?;
    tables.table(data, Tag::Hhea)?;
    tables.table(data, Tag::Hmtx)?;
    if tables.table(data, Tag::Glyf).is_some() && tables.table(data, Tag::Loca).is_some() {
        glyf::outline(data, tables, glyph, size, path)
    } else {
        cff::outline(data, tables, glyph, size, path)
    }
}

fn bitmaps(data: &[u8], tables: &Tables) -> bool {
    let has = |tag| tables.table(data, tag).is_some();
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

pub(super) fn paint(
    canvas: &mut Canvas,
    data: &[u8],
    tables: &Tables,
    glyph: u16,
    size: f32,
) -> Option<Raster> {
    let advance = f32::from(tables.advance(data, glyph)) * tables.factor(size);
    if let (Some(colr), Some(cpal)) = (tables.table(data, Tag::Colr), tables.table(data, Tag::Cpal))
        && let Some((placement, pixels)) =
            canvas
                .layers
                .render([colr, cpal], glyph, &mut canvas.mask, |layer, path| {
                    outline(data, tables, layer, size, path)
                })
    {
        return Some(raster(placement, advance, true, premultiplied(pixels)));
    }
    if bitmaps(data, tables)
        && let Some((placement, colored, pixels)) = canvas.bitmaps.render(data, tables, glyph, size)
    {
        let pixels = if colored {
            premultiplied(pixels)
        } else {
            pixels.iter().flat_map(|&alpha| [alpha; 4]).collect()
        };
        return Some(raster(placement, advance, colored, pixels));
    }
    canvas.path.clear();
    outline(data, tables, glyph, size, &mut canvas.path)?;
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
        let face = &self.faces[index];
        paint(
            &mut self.canvas,
            face.bytes(),
            &face.tables,
            glyph,
            self.size,
        )
    }
}
