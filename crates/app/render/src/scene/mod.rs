mod drawn;
mod emoji;
mod frame;
mod glyphs;
mod ligature;
mod paint;
mod popup;
mod rows;
mod slots;
mod tabs;
mod text;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use dartel_font::{Fonts, Library, Ligature, Metrics, Typeface};
use dartel_term::{Attrs, Picture, Progress, Rgb, SELECTION, Selection, Span};
use hc_internal::walker::glob::FnvMap;

use crate::atlas::Atlas;
use crate::gpu::{Layer, Quad};

pub use text::picker_caret;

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
    pub preedit: &'a str,
    pub selection: Option<Selection>,
    pub matches: &'a [Span],
    pub current: Option<Span>,
    pub link: Option<Span>,
    pub banner: Option<Banner<'a>>,
    pub tabs: &'a [String],
    pub states: &'a [TabState],
    pub progress: &'a [Option<Progress>],
    pub active: usize,
    pub hover: Option<Part>,
    pub width: u32,
    pub picker: Option<Picker<'a>>,
    pub sticky: Option<&'a str>,
    pub popup: Option<Popup<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Banner<'a> {
    pub text: &'a str,
    pub wrap: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub text: String,
    pub hint: String,
}

pub struct Picker<'a> {
    pub query: &'a str,
    pub choices: &'a [Choice],
    pub selected: usize,
}

pub struct Popup<'a> {
    pub at: [i32; 2],
    pub height: u32,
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
    underlined: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    joiner: bool,
    linker: bool,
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
    rows: Vec<Row>,
    relatives: Vec<Tiled>,
    slots: Vec<Slot>,
    marks: Range<usize>,
    tail: usize,
    inked: Range<usize>,
    spare: Vec<Quad>,
    bytes: Vec<u8>,
    writes: Vec<Range<usize>>,
    quads: Vec<Quad>,
    layers: Vec<Layer>,
    padding: i32,
    lift: i32,
    bar: bool,
    banner: Option<i32>,
    thumb: Option<[i32; 4]>,
    popup: Option<[i32; 4]>,
    popup_rows: Vec<(usize, [i32; 2])>,
    stale: bool,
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
        font_family: &str,
        font_fallback: &[String],
        font_size: f32,
        padding: i32,
        cell: [i32; 2],
        ligatures: bool,
    ) -> Option<Scene> {
        Some(Scene {
            fonts: Fonts::new(
                library,
                font_family,
                font_fallback,
                font_size,
                cell,
                ligatures,
            )?,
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
            rows: Vec::new(),
            relatives: Vec::new(),
            slots: Vec::new(),
            marks: 0..0,
            tail: 0,
            inked: 0..0,
            spare: Vec::new(),
            bytes: Vec::new(),
            writes: Vec::new(),
            quads: Vec::new(),
            layers: Vec::new(),
            padding,
            lift: 0,
            bar: false,
            banner: None,
            thumb: None,
            popup: None,
            popup_rows: Vec::new(),
            stale: true,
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

    pub fn balance(&mut self, height: u32) {
        let lift = slack(
            height as i32 - self.header() - 2 * self.padding,
            self.fonts.metrics().height,
        );
        self.stale |= self.lift != lift;
        self.lift = lift;
    }

    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    fn header(&self) -> i32 {
        if self.bar {
            self.fonts.metrics().height as i32 + self.padding
        } else {
            0
        }
    }

    fn top(&self) -> i32 {
        self.padding + self.header() + self.lift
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
    pub fn names(&self) -> Vec<String> {
        self.fonts.names()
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
        let metrics = self.fonts.metrics();
        let cells = |pixels: i32, cell: u32| {
            ((pixels - 2 * self.padding).max(0) as u32 / cell).max(1) as usize
        };
        (
            cells(height as i32 - self.header(), metrics.height),
            cells(width as i32, metrics.width),
        )
    }

    #[must_use]
    pub fn cell_at(&self, x: f64, y: f64) -> (usize, usize) {
        let metrics = self.fonts.metrics();
        let cell = |pixels: f64, origin: i32, cell: u32| {
            ((pixels as i32 - origin).max(0) as u32 / cell) as usize
        };
        (
            cell(y, self.top(), metrics.height),
            cell(x, self.padding, metrics.width),
        )
    }

    #[must_use]
    pub fn over_text(&self, x: f64, y: f64) -> bool {
        let (column, row) = (x as i32, y as i32);
        !self.over_tabs(y)
            && self.banner.is_none_or(|top| row < top)
            && self.thumb.is_none_or(|[left, top, width, height]| {
                !((left..left + width).contains(&column) && (top..top + height).contains(&row))
            })
            && !self.over_popup(x, y)
    }

    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn writes(&self) -> &[Range<usize>] {
        &self.writes
    }

    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    #[must_use]
    pub fn cell_origin(&self, line: usize, column: usize) -> (i32, i32) {
        (
            self.padding + column as i32 * self.fonts.metrics().width as i32,
            self.top() + line as i32 * self.fonts.metrics().height as i32,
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
