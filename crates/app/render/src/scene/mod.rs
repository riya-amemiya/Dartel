mod drawn;
mod emoji;
mod frame;
mod glyphs;
mod ligature;
mod paint;
mod popup;
mod preedit;
mod rows;
mod slots;
mod tabs;
mod text;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use dartel_font::{Fonts, Library, Ligature, Metrics, Setup, Typeface};
use dartel_term::{Attrs, Picture, Progress, Rgb, SELECTION, Selection, Span};
use hc_internal::walker::glob::FnvMap;

use crate::atlas::Atlas;
use crate::gpu::{Batch, Layer, Quad};

use frame::grasped;
use text::picker_caret;

pub use preedit::{Marks, Preedit};

const JOINER: char = '\u{200D}';
const SELECTOR: char = '\u{FE0F}';

#[derive(Clone, Copy, Debug, Default)]
struct Glyph {
    origin: [u16; 2],
    size: [u16; 2],
    left: i16,
    top: i16,
    advance: i16,
    colored: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    Curly,
    Dotted,
    Dashed,
}

#[derive(Debug)]
struct Tiled {
    picture: Arc<Picture>,
    quad: Quad,
    depth: i32,
    image: u32,
}

#[derive(Debug, Default)]
struct Row {
    backgrounds: Vec<Quad>,
    glyphs: Vec<Quad>,
    pictures: Vec<Tiled>,
    dirty: bool,
}

#[derive(Clone, Debug, Default)]
struct Slot {
    backgrounds: Range<usize>,
    glyphs: Range<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Look {
    foreground: Rgb,
    background: Option<Rgb>,
    underline: Rgb,
    attrs: Attrs,
    face: usize,
}

pub struct Overlay<'a> {
    pub focused: bool,
    pub caret: bool,
    pub preedit: Option<&'a Preedit>,
    pub selection: Option<Selection>,
    pub matches: &'a [Span],
    pub current: Option<Span>,
    pub link: Option<Span>,
    pub banner: Option<Banner<'a>>,
    pub sticky: Option<&'a str>,
    pub grasped: bool,
    pub chrome: Option<Chrome<'a>>,
}

pub struct Chrome<'a> {
    pub picker: Option<Picker<'a>>,
    pub tabs: &'a [String],
    pub states: &'a [TabState],
    pub progress: &'a [Option<Progress>],
    pub typed: &'a [bool],
    pub active: usize,
    pub hover: Option<Part>,
    pub popup: Option<Popup<'a>>,
}

#[derive(Clone, Debug)]
pub struct Banner<'a> {
    pub text: &'a str,
    pub wrap: bool,
    pub marks: Marks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub text: String,
    pub hint: String,
}

pub struct Picker<'a> {
    pub query: &'a str,
    pub marks: Marks,
    pub choices: &'a [Choice],
    pub selected: usize,
}

pub struct Popup<'a> {
    pub at: [i32; 2],
    pub choices: &'a [Option<Choice>],
    pub selected: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabState {
    Idle,
    Running,
    Attention,
    Exited,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Tab(usize),
    Close(usize),
    New,
}

struct Label<'a> {
    line: usize,
    column: usize,
    text: &'a str,
    ink: Rgb,
    paper: Rgb,
    marks: Marks,
}

#[derive(Clone, Copy, Debug)]
struct Field {
    left: i32,
    top: i32,
    cols: usize,
    lines: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    joiner: bool,
    linker: bool,
}

struct Sheet {
    area: Option<[i32; 4]>,
    rows: Vec<Row>,
    relatives: Vec<Tiled>,
    slots: Vec<Slot>,
    marks: Range<usize>,
    tail: usize,
    inked: Range<usize>,
    bytes: Vec<u8>,
    writes: Vec<Range<usize>>,
    layers: Vec<Layer>,
    lift: i32,
    slide: i32,
    rise: i32,
    banner: Option<i32>,
    thumb: Option<[i32; 4]>,
    stale: bool,
}

impl Default for Sheet {
    fn default() -> Sheet {
        Sheet {
            area: None,
            rows: Vec::new(),
            relatives: Vec::new(),
            slots: Vec::new(),
            marks: 0..0,
            tail: 0,
            inked: 0..0,
            bytes: Vec::new(),
            writes: Vec::new(),
            layers: Vec::new(),
            lift: 0,
            slide: 0,
            rise: 0,
            banner: None,
            thumb: None,
            stale: true,
        }
    }
}

impl Sheet {
    fn forget(&mut self) {
        self.rows.clear();
        self.slots.clear();
        self.stale = true;
    }

    fn place(&mut self, area: Option<[i32; 4]>, lift: i32) {
        self.stale |= self.area != area || self.lift != lift;
        self.area = area;
        self.lift = lift;
    }

    fn batch(&self) -> Batch<'_> {
        Batch {
            bytes: &self.bytes,
            writes: &self.writes,
            layers: &self.layers,
            clip: self.area,
        }
    }
}

pub struct Scene {
    fonts: Fonts,
    ascii: [[Option<Glyph>; 128]; 4],
    glyphs: FnvMap<(char, usize), Glyph>,
    shaped: HashMap<(u16, usize), Glyph>,
    joins: Vec<Ligature>,
    chains: Vec<Range<usize>>,
    seen: Seen,
    text: String,
    patterns: [Option<Glyph>; 3],
    dot: Option<Glyph>,
    cross: Option<Glyph>,
    pad: Option<Glyph>,
    atlas: Atlas,
    generation: u64,
    sheet: Sheet,
    parked: Vec<Sheet>,
    at: usize,
    frame: Sheet,
    borders: Vec<[i32; 4]>,
    spare: Vec<Quad>,
    quads: Vec<Quad>,
    size: [u32; 2],
    padding: i32,
    bar: bool,
    popup: Option<[i32; 4]>,
    popup_rows: Vec<(usize, [i32; 2])>,
    selection: Rgb,
    ink: Option<Rgb>,
}

fn slack(room: i32, cell: u32) -> i32 {
    if room < cell as i32 {
        0
    } else {
        room % cell as i32 / 2
    }
}

impl Scene {
    #[must_use]
    pub fn new(
        library: Library,
        setup: Setup,
        font_size: f32,
        padding: i32,
        cell: [i32; 2],
    ) -> Option<Scene> {
        Some(Scene {
            fonts: Fonts::new(library, setup, font_size, cell)?,
            ascii: [[None; 128]; 4],
            glyphs: HashMap::default(),
            shaped: HashMap::new(),
            joins: Vec::new(),
            chains: Vec::new(),
            seen: Seen::default(),
            text: String::new(),
            patterns: [None; 3],
            dot: None,
            cross: None,
            pad: None,
            atlas: Atlas::default(),
            generation: 0,
            sheet: Sheet::default(),
            parked: Vec::new(),
            at: 0,
            frame: Sheet::default(),
            borders: Vec::new(),
            spare: Vec::new(),
            quads: Vec::new(),
            size: [0; 2],
            padding,
            bar: false,
            popup: None,
            popup_rows: Vec::new(),
            selection: SELECTION,
            ink: None,
        })
    }

    pub fn set_selection(&mut self, background: Rgb, foreground: Option<Rgb>) {
        self.selection = background;
        self.ink = foreground;
    }

    pub fn set_atlas(&mut self, atlas: Atlas) {
        self.atlas = atlas;
        self.forget_glyphs();
    }

    pub fn arrange(&mut self, size: [u32; 2], areas: &[[i32; 4]], borders: &[[i32; 4]]) {
        self.size = size;
        self.turn(0);
        self.parked.resize_with(areas.len(), Sheet::default);
        if areas.is_empty() {
            self.sheet
                .place(None, self.lift(size[1] as i32 - self.header()));
        }
        for (index, area) in areas.iter().enumerate() {
            self.turn(index);
            self.sheet.place(Some(*area), self.lift(area[3]));
        }
        self.frame.bytes.clear();
        self.borders.clear();
        self.borders.extend_from_slice(borders);
    }

    pub fn invalidate(&mut self) {
        self.sheet.stale = true;
        for sheet in &mut self.parked {
            sheet.stale = true;
        }
    }

    pub fn stale(&mut self, index: usize) -> bool {
        if self.atlas.generation() != self.generation {
            self.forget_glyphs();
        }
        self.sheet(index).stale
    }

    pub fn hold(&mut self, index: usize) {
        self.turn(index);
        self.sheet.writes.clear();
    }

    fn turn(&mut self, index: usize) {
        if index != self.at && index < self.parked.len() {
            std::mem::swap(&mut self.sheet, &mut self.parked[self.at]);
            std::mem::swap(&mut self.sheet, &mut self.parked[index]);
            self.at = index;
        }
    }

    fn sheet(&self, index: usize) -> &Sheet {
        self.parked
            .get(index)
            .filter(|_| index != self.at)
            .unwrap_or(&self.sheet)
    }

    #[must_use]
    pub fn header(&self) -> i32 {
        if self.bar {
            self.fonts.metrics().height as i32 + self.padding
        } else {
            0
        }
    }

    fn lift(&self, height: i32) -> i32 {
        slack(height - 2 * self.padding, self.fonts.metrics().height)
    }

    fn field(&self) -> Field {
        let [width, height] = self.size;
        let (lines, cols) = self.grid_size(width, height);
        let header = self.header();
        Field {
            left: self.padding,
            top: self.padding + header + self.lift(height as i32 - header),
            cols,
            lines,
        }
    }

    #[must_use]
    pub fn picker_origin(&self, query: &str) -> (i32, i32) {
        let field = self.field();
        let column = picker_caret(field.cols, query) as i32;
        (
            field.left + column * self.fonts.metrics().width as i32,
            field.top,
        )
    }

    fn origin(&self, sheet: &Sheet) -> [i32; 2] {
        let [left, top] = sheet
            .area
            .map_or_else(|| [0, self.header()], |[left, top, ..]| [left, top]);
        [
            self.padding + left,
            self.padding + top + sheet.lift - sheet.rise,
        ]
    }

    fn left(&self) -> i32 {
        self.origin(&self.sheet)[0]
    }

    fn row_top(&self, line: usize) -> i32 {
        self.top() - self.sheet.slide + line as i32 * self.fonts.metrics().height as i32
    }

    fn top(&self) -> i32 {
        self.origin(&self.sheet)[1]
    }

    fn crest(&self) -> i32 {
        self.top() + self.sheet.rise
    }

    #[must_use]
    pub fn metrics(&self) -> Metrics {
        self.fonts.metrics()
    }

    #[must_use]
    pub fn families(&self) -> Vec<(String, bool)> {
        self.fonts.families()
    }

    #[must_use]
    pub fn library(&self) -> Library {
        self.fonts.library()
    }

    pub fn interface_fonts(&mut self) -> [Vec<Typeface>; 2] {
        self.fonts.interface()
    }

    pub fn rescale(&mut self, font_size: f32, padding: i32, cell: [i32; 2]) {
        self.fonts.set_size(font_size, cell);
        self.padding = padding;
        self.forget_glyphs();
    }

    #[must_use]
    pub fn window_size(&self, columns: usize, lines: usize) -> [u32; 2] {
        let metrics = self.fonts.metrics();
        let margin = 2 * self.padding.max(0) as u32;
        [
            columns as u32 * metrics.width + margin,
            self.header() as u32 + lines as u32 * metrics.height + margin,
        ]
    }

    #[must_use]
    pub fn grid_size(&self, width: u32, height: u32) -> (usize, usize) {
        self.pane_size(width as i32, height as i32 - self.header())
    }

    #[must_use]
    pub fn pane_size(&self, width: i32, height: i32) -> (usize, usize) {
        let metrics = self.fonts.metrics();
        let cells = |pixels: i32, cell: u32| {
            ((pixels - 2 * self.padding).max(0) as u32 / cell).max(1) as usize
        };
        (cells(height, metrics.height), cells(width, metrics.width))
    }

    #[must_use]
    pub fn cell_at(&self, index: usize, x: f64, y: f64) -> (usize, usize) {
        let metrics = self.fonts.metrics();
        let [left, top] = self.origin(self.sheet(index));
        let cell = |pixels: f64, origin: i32, cell: u32| {
            ((pixels as i32 - origin).max(0) as u32 / cell) as usize
        };
        (cell(y, top, metrics.height), cell(x, left, metrics.width))
    }

    fn covered(&self, index: usize, x: f64, y: f64) -> bool {
        self.over_tabs(y)
            || self.sheet(index).banner.is_some_and(|top| y as i32 >= top)
            || self.over_popup(x, y)
    }

    #[must_use]
    pub fn over_text(&self, index: usize, x: f64, y: f64) -> bool {
        !self.covered(index, x, y) && self.thumb_at(index, x, y).is_none()
    }

    #[must_use]
    pub fn thumb_at(&self, index: usize, x: f64, y: f64) -> Option<i32> {
        self.sheet(index)
            .thumb
            .filter(|_| !self.covered(index, x, y))
            .and_then(|thumb| grasped(thumb, self.padding, x as i32, y as i32))
    }

    #[must_use]
    pub fn batches(&self) -> Vec<Batch<'_>> {
        if self.parked.is_empty() {
            return vec![self.sheet.batch()];
        }
        (0..self.parked.len())
            .map(|index| self.sheet(index).batch())
            .chain(std::iter::once(self.frame.batch()))
            .collect()
    }

    #[must_use]
    pub fn cell_origin(&self, index: usize, line: usize, column: usize) -> (i32, i32) {
        let metrics = self.fonts.metrics();
        let [left, top] = self.origin(self.sheet(index));
        (
            left + column as i32 * metrics.width as i32,
            top + line as i32 * metrics.height as i32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::slack;

    pub(super) fn column(pixels: &[u8], width: usize, x: usize) -> Vec<u8> {
        pixels.iter().skip(x).step_by(width).copied().collect()
    }

    #[test]
    fn leftover_height_goes_half_above_the_grid() {
        assert_eq!(slack(100, 16), 2);
    }

    #[test]
    fn height_of_whole_lines_leaves_no_leftover() {
        assert_eq!(slack(96, 16), 0);
    }

    #[test]
    fn height_below_one_line_leaves_no_leftover() {
        assert_eq!(slack(10, 16), 0);
    }
}
