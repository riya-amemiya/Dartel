use std::collections::HashMap;

use super::face::Tables;
use super::raster::{Canvas, paint};
use super::{Data, Raster, Typeface};

pub const PROPORTIONAL: usize = 0;
pub const MONOSPACE: usize = 1;

struct Source {
    data: Data,
    tables: Tables,
}

impl Source {
    fn bytes(&self) -> &[u8] {
        (*self.data).as_ref()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub ascent: f32,
    pub height: f32,
}

pub struct Typesetter {
    families: [Vec<Source>; 2],
    found: [HashMap<char, (usize, u16)>; 2],
    canvas: Canvas,
}

impl Typesetter {
    #[must_use]
    pub fn new(families: [Vec<Typeface>; 2]) -> Typesetter {
        Typesetter {
            families: families.map(|faces| {
                faces
                    .into_iter()
                    .filter_map(|face| {
                        let data = (*face.data).as_ref();
                        let tables = Tables::read(data, face.index)?.vary(data, face.weight);
                        Some(Source {
                            data: face.data,
                            tables,
                        })
                    })
                    .collect()
            }),
            found: Default::default(),
            canvas: Canvas::default(),
        }
    }

    fn find(&mut self, c: char, family: usize) -> Option<(usize, u16)> {
        let sources = self
            .families
            .get(family)
            .filter(|sources| !sources.is_empty())?;
        if let Some(&found) = self.found[family].get(&c) {
            return Some(found);
        }
        let found = sources
            .iter()
            .enumerate()
            .find_map(|(index, source)| {
                let glyph = source.tables.glyph(source.bytes(), c);
                (glyph != 0).then_some((index, glyph))
            })
            .unwrap_or((0, 0));
        self.found[family].insert(c, found);
        Some(found)
    }

    #[must_use]
    pub fn line(&self, family: usize, size: f32) -> Line {
        self.families
            .get(family)
            .and_then(|sources| sources.first())
            .map_or(
                Line {
                    ascent: size,
                    height: size,
                },
                |source| {
                    let metrics = source.tables.metrics(source.bytes()).scale(size);
                    Line {
                        ascent: metrics.ascent,
                        height: metrics.ascent + metrics.descent + metrics.leading,
                    }
                },
            )
    }

    pub fn advance(&mut self, c: char, family: usize, size: f32) -> f32 {
        self.find(c, family).map_or(0.0, |(index, glyph)| {
            let source = &self.families[family][index];
            source.tables.advance(source.bytes(), glyph) * source.tables.factor(size)
        })
    }

    pub fn rasterize(&mut self, c: char, family: usize, size: f32) -> Option<Raster> {
        let (index, glyph) = self.find(c, family)?;
        let source = &self.families[family][index];
        paint(
            &mut self.canvas,
            source.bytes(),
            &source.tables,
            glyph,
            size,
        )
    }
}
