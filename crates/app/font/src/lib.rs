mod fallback;
mod families;
mod raster;
mod shape;

use std::collections::HashMap;
use std::sync::Arc;

use fontdb::{Database, Family, ID, Query, Stretch, Style, Weight};
use swash::scale::ScaleContext;
use swash::shape::ShapeContext;
use swash::{CacheKey, FontRef};

use shape::ligates;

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

pub const REGULAR: usize = 0;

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
    cell: [i32; 2],
    metrics: Metrics,
}

impl Fonts {
    #[must_use]
    pub fn new(
        Library(database): Library,
        family: &str,
        fallback: &[String],
        size: f32,
        cell: [i32; 2],
        ligatures: bool,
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
            cell,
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
        fonts.ligatures = ligatures && ligates(fonts.faces[fonts.styles[REGULAR]].font());
        Some(fonts)
    }

    #[must_use]
    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    #[must_use]
    pub fn ligatures(&self) -> bool {
        self.ligatures
    }

    pub fn set_size(&mut self, size: f32, cell: [i32; 2]) {
        self.size = size;
        self.cell = cell;
        self.metrics = self.measure();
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
        let [wider, taller] = self.cell;
        let rise = taller / 2;
        Metrics {
            width: (font
                .glyph_metrics(&[])
                .scale(self.size)
                .advance_width(font.charmap().map('M'))
                .round() as i32
                + wider)
                .max(1) as u32,
            height: ((metrics.ascent + metrics.descent + metrics.leading).ceil() as i32 + taller)
                .max(1) as u32,
            ascent: metrics.ascent.round() as i32 + rise,
            underline: (metrics.ascent - metrics.underline_offset).round() as i32 + rise,
            strikeout: (metrics.ascent - metrics.strikeout_offset).round() as i32 + rise,
            stroke: metrics.stroke_size.round().max(1.0) as u32,
        }
    }

    #[must_use]
    pub fn face(&self, style: usize) -> usize {
        self.styles[style]
    }
}
