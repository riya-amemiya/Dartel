mod be;
mod bitmap;
mod cff;
mod cluster;
mod color;
mod coverage;
mod database;
mod face;
mod fallback;
mod families;
mod features;
mod fixed;
#[cfg(not(target_os = "macos"))]
mod fontconfig;
mod glyf;
mod glyphs;
mod gsub;
mod gvar;
mod mask;
mod morx;
mod outline;
mod raster;
mod sfnt;
mod shape;
mod typeset;
mod variation;
#[cfg(not(target_os = "macos"))]
mod xml;

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use memmap2::Mmap;

use database::Database;
use face::Tables;
use raster::Canvas;
use shape::{Shaper, Substitution};

pub use features::Feature;
pub use typeset::{Line, MONOSPACE, PROPORTIONAL, Typesetter};

#[cfg(target_os = "macos")]
const FAMILIES: &[&str] = &["Menlo", "Monaco"];
#[cfg(not(target_os = "macos"))]
const FAMILIES: &[&str] = &["DejaVu Sans Mono", "Liberation Mono"];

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

type Data = Arc<dyn AsRef<[u8]> + Send + Sync>;

pub type Chosen = ([u8; 4], u16);

fn map(path: &Path) -> Option<Mmap> {
    let file = File::open(path).ok()?;
    unsafe { Mmap::map(&file) }.ok()
}

struct Face {
    id: usize,
    weight: u16,
    data: Data,
    tables: Tables,
    substitution: Option<Substitution>,
    styled: [Option<usize>; 4],
}

impl Face {
    fn bytes(&self) -> &[u8] {
        (*self.data).as_ref()
    }

    fn glyph(&self, c: char) -> u16 {
        self.tables.glyph(self.bytes(), c)
    }

    fn advance(&self, glyph: u16, size: f32) -> f32 {
        self.tables.advance(self.bytes(), glyph) * self.tables.factor(size)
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
    pub weight: u16,
}

#[derive(Clone, Copy)]
pub struct Setup<'a> {
    pub family: &'a str,
    pub fallback: &'a [String],
    pub features: &'a [Chosen],
    pub ligatures: bool,
}

#[derive(Clone)]
pub struct Library(Arc<Database>);

impl Library {
    #[must_use]
    pub fn load() -> Library {
        Library(Arc::new(Database::load()))
    }

    #[must_use]
    pub fn open(directory: PathBuf) -> Library {
        Library(Arc::new(Database::open(directory)))
    }

    pub fn index(&self) {
        self.0.index();
    }
}

pub struct Fonts {
    database: Arc<Database>,
    faces: Vec<Face>,
    styles: [usize; 4],
    preferred: Vec<usize>,
    fallbacks: HashMap<char, Option<usize>>,
    emoji: HashMap<char, Option<usize>>,
    canvas: Canvas,
    shaper: Shaper,
    shapes: [HashMap<String, Box<[Ligature]>>; 4],
    sequences: [HashMap<String, Option<(usize, u16)>>; 4],
    features: Box<[Chosen]>,
    ligatures: bool,
    size: f32,
    cell: [i32; 2],
    metrics: Metrics,
}

fn regular(database: &Database, family: &str) -> Option<usize> {
    database
        .family(family)
        .or_else(|| {
            FAMILIES
                .iter()
                .copied()
                .chain([database.monospace()])
                .find_map(|name| database.family(name))
        })
        .or_else(|| database.faces().iter().position(|face| face.monospaced))
        .or_else(|| (!database.faces().is_empty()).then_some(0))
}

impl Fonts {
    #[must_use]
    pub fn new(
        Library(database): Library,
        setup: Setup,
        size: f32,
        cell: [i32; 2],
    ) -> Option<Fonts> {
        let regular = regular(&database, setup.family)?;
        let styled = |style| database.styled(regular, style).unwrap_or(regular);
        let ids = [regular, styled(1), styled(2), styled(3)];
        let preferred = setup
            .fallback
            .iter()
            .filter_map(|name| database.family(name))
            .collect();
        let mut fonts = Fonts {
            database,
            faces: Vec::new(),
            styles: [0; 4],
            preferred,
            fallbacks: HashMap::new(),
            emoji: HashMap::new(),
            canvas: Canvas::default(),
            shaper: Shaper::new(),
            shapes: Default::default(),
            sequences: Default::default(),
            features: setup.features.into(),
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
            fonts.load(ids[0], 0)?,
            fonts.load(ids[1], 1)?,
            fonts.load(ids[2], 2)?,
            fonts.load(ids[3], 3)?,
        ];
        fonts.metrics = fonts.measure();
        fonts.ligatures = setup.ligatures && fonts.ligates();
        Some(fonts)
    }

    #[must_use]
    pub fn library(&self) -> Library {
        Library(Arc::clone(&self.database))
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

    fn shared(&self, file: usize) -> Option<&Data> {
        let faces = self.database.faces();
        self.faces
            .iter()
            .find(|loaded| faces[loaded.id].file == file)
            .map(|loaded| &loaded.data)
    }

    fn source(&self, id: usize) -> Option<(Data, u32)> {
        let face = self.database.faces().get(id)?;
        let data = match self.shared(face.file) {
            Some(data) => Arc::clone(data),
            None => Arc::new(map(&face.path)?),
        };
        Some((data, face.index))
    }

    fn load(&mut self, id: usize, style: usize) -> Option<usize> {
        let weight = self.database.weight(id, style)?;
        if let Some(index) = self
            .faces
            .iter()
            .position(|face| (face.id, face.weight) == (id, weight))
        {
            return Some(index);
        }
        let (data, index) = self.source(id)?;
        let tables = Tables::read((*data).as_ref(), index)?.vary((*data).as_ref(), weight);
        self.faces.push(Face {
            id,
            weight,
            data,
            tables,
            substitution: None,
            styled: [None; 4],
        });
        Some(self.faces.len() - 1)
    }

    fn measure(&self) -> Metrics {
        let face = &self.faces[self.styles[REGULAR]];
        let metrics = face.tables.metrics(face.bytes()).scale(self.size);
        let [wider, taller] = self.cell;
        let rise = taller / 2;
        Metrics {
            width: (face.advance(face.glyph('M'), self.size).round() as i32 + wider).max(1) as u32,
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
