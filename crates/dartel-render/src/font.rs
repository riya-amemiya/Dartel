use std::collections::{BTreeMap, HashMap};
use std::ops::ControlFlow;
use std::sync::Arc;

use fontdb::{Database, Family, ID, Query, Stretch, Style, Weight};
use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::text::cluster::{CharCluster, Parser, Token};
use swash::text::{Codepoint, Script};
use swash::zeno::Format;
use swash::{CacheKey, FontRef, Tag, tag_from_bytes};
use unicode_width::UnicodeWidthChar;

#[cfg(target_os = "macos")]
const FAMILIES: &[Family<'static>] = &[
    Family::Name("Menlo"),
    Family::Name("Monaco"),
    Family::Monospace,
];
#[cfg(not(target_os = "macos"))]
const FAMILIES: &[Family<'static>] = &[
    Family::Name("DejaVu Sans Mono"),
    Family::Name("Liberation Mono"),
    Family::Monospace,
];

#[cfg(target_os = "macos")]
const FALLBACKS: &[&str] = &["Hiragino Sans", "Apple Color Emoji", "Apple Symbols"];
#[cfg(not(target_os = "macos"))]
const FALLBACKS: &[&str] = &[
    "Noto Sans Mono CJK JP",
    "Noto Sans CJK JP",
    "IPAGothic",
    "Noto Color Emoji",
    "DejaVu Sans Mono",
];

#[cfg(target_os = "macos")]
const INTERFACE: &[&str] = &["Hiragino Sans", "Helvetica Neue"];
#[cfg(not(target_os = "macos"))]
const INTERFACE: &[&str] = &["Noto Sans CJK JP", "DejaVu Sans", "Liberation Sans"];

pub const REGULAR: usize = 0;
const SCRIPTS: [Tag; 2] = [tag_from_bytes(b"DFLT"), tag_from_bytes(b"latn")];
const LIGATING: [Tag; 3] = [
    tag_from_bytes(b"calt"),
    tag_from_bytes(b"liga"),
    tag_from_bytes(b"clig"),
];
const SHAPES: usize = 4096;
const COLORS: [Tag; 3] = [
    tag_from_bytes(b"COLR"),
    tag_from_bytes(b"sbix"),
    tag_from_bytes(b"CBDT"),
];

struct Face {
    id: ID,
    data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    offset: u32,
    key: CacheKey,
}

impl Face {
    fn font(&self) -> FontRef<'_> {
        FontRef {
            data: (*self.data).as_ref(),
            offset: self.offset,
            key: self.key,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub width: u32,
    pub height: u32,
    pub ascent: i32,
    pub underline: i32,
    pub strikeout: i32,
    pub stroke: u32,
}

pub struct Raster {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub advance: f32,
    pub colored: bool,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ligature {
    pub start: usize,
    pub cells: usize,
    pub glyph: u16,
}

pub struct Typeface {
    pub data: Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub index: u32,
}

pub struct Library(Database);

impl Library {
    #[must_use]
    pub fn load() -> Library {
        let mut database = Database::new();
        database.load_system_fonts();
        Library(database)
    }
}

pub struct Fonts {
    database: Database,
    faces: Vec<Face>,
    styles: [usize; 4],
    preferred: Vec<ID>,
    fallbacks: HashMap<char, Option<usize>>,
    emoji: HashMap<char, Option<usize>>,
    context: ScaleContext,
    shaper: ShapeContext,
    shapes: [HashMap<String, Box<[Ligature]>>; 4],
    sequences: [HashMap<String, Option<(usize, u16)>>; 4],
    ligatures: bool,
    size: f32,
    metrics: Metrics,
}

fn ligates(font: FontRef<'_>) -> bool {
    font.writing_systems()
        .filter(|system| SCRIPTS.contains(&system.script_tag()))
        .flat_map(|system| system.features())
        .any(|feature| LIGATING.contains(&feature.tag()))
}

fn colored(font: FontRef<'_>) -> bool {
    COLORS.iter().any(|&tag| font.table(tag).is_some())
}

fn textual(c: char) -> bool {
    c.width() != Some(2)
}

fn premultiplied(mut pixels: Vec<u8>) -> Vec<u8> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        for channel in 0..3 {
            pixel[channel] = (u16::from(pixel[channel]) * u16::from(pixel[3]) / 255) as u8;
        }
    }
    pixels
}

impl Fonts {
    pub fn new(
        Library(database): Library,
        family: &str,
        fallback: &[String],
        size: f32,
    ) -> Option<Fonts> {
        let regular = database
            .query(&Query {
                families: &[Family::Name(family)],
                ..Query::default()
            })
            .or_else(|| {
                database.query(&Query {
                    families: FAMILIES,
                    ..Query::default()
                })
            })
            .or_else(|| {
                database
                    .faces()
                    .find(|face| face.monospaced)
                    .map(|face| face.id)
            })
            .or_else(|| database.faces().next().map(|face| face.id))?;
        let family = database.face(regular)?.families.first()?.0.clone();
        let variant = |weight, style| {
            database
                .query(&Query {
                    families: &[Family::Name(&family)],
                    weight,
                    stretch: Stretch::Normal,
                    style,
                })
                .unwrap_or(regular)
        };
        let ids = [
            regular,
            variant(Weight::BOLD, Style::Normal),
            variant(Weight::NORMAL, Style::Italic),
            variant(Weight::BOLD, Style::Italic),
        ];
        let preferred = fallback
            .iter()
            .filter_map(|name| {
                database.query(&Query {
                    families: &[Family::Name(name)],
                    ..Query::default()
                })
            })
            .collect();
        let mut fonts = Fonts {
            database,
            faces: Vec::new(),
            styles: [0; 4],
            preferred,
            fallbacks: HashMap::new(),
            emoji: HashMap::new(),
            context: ScaleContext::new(),
            shaper: ShapeContext::new(),
            shapes: Default::default(),
            sequences: Default::default(),
            ligatures: false,
            size,
            metrics: Metrics {
                width: 1,
                height: 1,
                ascent: 0,
                underline: 0,
                strikeout: 0,
                stroke: 1,
            },
        };
        fonts.styles = [
            fonts.load(ids[0])?,
            fonts.load(ids[1])?,
            fonts.load(ids[2])?,
            fonts.load(ids[3])?,
        ];
        fonts.metrics = fonts.measure();
        fonts.ligatures = ligates(fonts.faces[fonts.styles[REGULAR]].font());
        Some(fonts)
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    pub fn ligatures(&self) -> bool {
        self.ligatures
    }

    pub fn set_size(&mut self, size: f32) {
        self.size = size;
        self.metrics = self.measure();
    }

    pub fn families(&self) -> Vec<(String, bool)> {
        let mut families = BTreeMap::new();
        for face in self.database.faces() {
            if let Some((name, _)) = face.families.first()
                && !name.starts_with('.')
            {
                families
                    .entry(name.clone())
                    .and_modify(|monospaced| *monospaced |= face.monospaced)
                    .or_insert(face.monospaced);
            }
        }
        families.into_iter().collect()
    }

    fn named(&self, names: &[&str]) -> Vec<ID> {
        names
            .iter()
            .filter_map(|name| {
                self.database.query(&Query {
                    families: &[Family::Name(name)],
                    ..Query::default()
                })
            })
            .collect()
    }

    fn typefaces(&mut self, ids: &[ID]) -> Vec<Typeface> {
        let mut seen = Vec::new();
        ids.iter()
            .filter_map(|&id| {
                if seen.contains(&id) {
                    return None;
                }
                seen.push(id);
                let slot = self.load(id)?;
                Some(Typeface {
                    data: Arc::clone(&self.faces[slot].data),
                    index: self.database.face(id)?.index,
                })
            })
            .collect()
    }

    pub fn interface(&mut self) -> [Vec<Typeface>; 2] {
        let regular = self.faces[self.styles[REGULAR]].id;
        let fallbacks = self.named(FALLBACKS);
        let proportional: Vec<ID> = self
            .named(INTERFACE)
            .into_iter()
            .chain([regular])
            .chain(fallbacks.iter().copied())
            .collect();
        let monospace: Vec<ID> = [regular].into_iter().chain(fallbacks).collect();
        [self.typefaces(&proportional), self.typefaces(&monospace)]
    }

    fn load(&mut self, id: ID) -> Option<usize> {
        if let Some(index) = self.faces.iter().position(|face| face.id == id) {
            return Some(index);
        }
        let (data, index) = unsafe { self.database.make_shared_face_data(id) }?;
        let (offset, key) = FontRef::from_index((*data).as_ref(), index as usize)
            .map(|font| (font.offset, font.key))?;
        self.faces.push(Face {
            id,
            data,
            offset,
            key,
        });
        Some(self.faces.len() - 1)
    }

    fn measure(&self) -> Metrics {
        let font = self.faces[self.styles[REGULAR]].font();
        let metrics = font.metrics(&[]).scale(self.size);
        Metrics {
            width: font
                .glyph_metrics(&[])
                .scale(self.size)
                .advance_width(font.charmap().map('M'))
                .round()
                .max(1.0) as u32,
            height: (metrics.ascent + metrics.descent + metrics.leading)
                .ceil()
                .max(1.0) as u32,
            ascent: metrics.ascent.round() as i32,
            underline: (metrics.ascent - metrics.underline_offset).round() as i32,
            strikeout: (metrics.ascent - metrics.strikeout_offset).round() as i32,
            stroke: metrics.stroke_size.round().max(1.0) as u32,
        }
    }

    fn resolve(&mut self, c: char, style: usize) -> Option<(usize, u16)> {
        for index in [self.styles[style], self.styles[REGULAR]] {
            let glyph = self.faces[index].font().charmap().map(c);
            if glyph != 0 {
                return Some((index, glyph));
            }
        }
        let index = if let Some(&cached) = self.fallbacks.get(&c) {
            cached
        } else {
            let found = self.discover(c);
            self.fallbacks.insert(c, found);
            found
        }?;
        Some((index, self.faces[index].font().charmap().map(c)))
    }

    fn candidates(&self) -> impl Iterator<Item = ID> + '_ {
        self.preferred
            .iter()
            .copied()
            .chain(FALLBACKS.iter().filter_map(|name| {
                self.database.query(&Query {
                    families: &[Family::Name(name)],
                    ..Query::default()
                })
            }))
            .chain(
                self.database
                    .faces()
                    .filter(|face| face.monospaced)
                    .map(|face| face.id),
            )
            .chain(self.database.faces().map(|face| face.id))
    }

    fn covers(&self, id: ID, c: char) -> Option<bool> {
        self.database
            .with_face_data(id, |data, index| {
                FontRef::from_index(data, index as usize)
                    .filter(|font| font.charmap().map(c) != 0)
                    .map(colored)
            })
            .flatten()
    }

    #[cold]
    fn discover(&mut self, c: char) -> Option<usize> {
        let text = textual(c);
        let id = match self
            .candidates()
            .try_fold(None, |backup, id| match self.covers(id, c) {
                Some(true) if text => ControlFlow::Continue(backup.or(Some(id))),
                Some(_) => ControlFlow::Break(id),
                None => ControlFlow::Continue(backup),
            }) {
            ControlFlow::Break(id) => id,
            ControlFlow::Continue(backup) => backup?,
        };
        self.load(id)
    }

    fn colorful(&mut self, c: char) -> Option<usize> {
        if let Some(&cached) = self.emoji.get(&c) {
            return cached;
        }
        let id = self
            .candidates()
            .find(|&id| self.covers(id, c) == Some(true));
        let found = id.and_then(|id| self.load(id));
        self.emoji.insert(c, found);
        found
    }

    pub fn shape(&mut self, text: &str, style: usize) -> &[Ligature] {
        if !self.shapes[style].contains_key(text) {
            let found = self.substitute(text, style);
            if self.shapes[style].len() >= SHAPES {
                self.shapes[style].clear();
            }
            self.shapes[style].insert(text.to_owned(), found);
        }
        &self.shapes[style][text]
    }

    fn substitute(&mut self, text: &str, style: usize) -> Box<[Ligature]> {
        let font = self.faces[self.styles[style]].font();
        let charmap = font.charmap();
        let nominal: Vec<u16> = text.chars().map(|c| charmap.map(c)).collect();
        let mut shaper = self.shaper.builder(font).script(Script::Latin).build();
        let mut cluster = CharCluster::new();
        let mut parser = Parser::new(
            Script::Latin,
            text.chars().enumerate().map(|(index, ch)| Token {
                ch,
                offset: index as u32,
                len: 1,
                info: ch.properties().into(),
                data: 0,
            }),
        );
        while parser.next(&mut cluster) {
            cluster.map(|c| charmap.map(c));
            shaper.add_cluster(&cluster);
        }
        let mut found = Vec::new();
        shaper.shape_with(|cluster| {
            let range = cluster.source.to_range();
            if let Some(glyph) = cluster.glyphs.first()
                && (range.len() > 1 || nominal.get(range.start) != Some(&glyph.id))
            {
                found.push(Ligature {
                    start: range.start,
                    cells: range.len(),
                    glyph: glyph.id,
                });
            }
        });
        found.into()
    }

    pub fn unite(&mut self, text: &str, style: usize) -> Option<(usize, u16)> {
        if let Some(&united) = self.sequences[style].get(text) {
            return united;
        }
        let united = self.merge(text, style);
        if self.sequences[style].len() >= SHAPES {
            self.sequences[style].clear();
        }
        self.sequences[style].insert(text.to_owned(), united);
        united
    }

    fn drawing(&self, c: char, style: usize) -> Option<usize> {
        [self.styles[style], self.styles[REGULAR]]
            .into_iter()
            .find(|&index| self.faces[index].font().charmap().map(c) != 0)
            .or_else(|| self.fallbacks.get(&c).copied().flatten())
    }

    fn merge(&mut self, text: &str, style: usize) -> Option<(usize, u16)> {
        let first = text.chars().next()?;
        let index = self
            .colorful(first)
            .or_else(|| self.drawing(first, style))?;
        let mut shaper = self
            .shaper
            .builder(self.faces[index].font())
            .script(Script::Latin)
            .build();
        shaper.add_str(text);
        let mut glyphs = Vec::new();
        shaper.shape_with(|cluster| glyphs.extend(cluster.glyphs.iter().map(|glyph| glyph.id)));
        match glyphs[..] {
            [glyph] if glyph != 0 => Some((index, glyph)),
            _ => None,
        }
    }

    pub fn face(&self, style: usize) -> usize {
        self.styles[style]
    }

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

#[cfg(test)]
mod tests {
    use super::textual;

    #[test]
    fn symbol_with_a_text_default_is_textual() {
        assert!(textual('\u{23FA}'));
        assert!(textual('\u{26A0}'));
    }

    #[test]
    fn emoji_with_an_emoji_default_is_not_textual() {
        assert!(!textual('\u{1F600}'));
        assert!(!textual('\u{2705}'));
    }

    #[test]
    fn wide_ideograph_is_not_textual() {
        assert!(!textual('\u{4E2D}'));
    }
}
