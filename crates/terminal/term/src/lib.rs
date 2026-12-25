mod cell;
mod charset;
mod commands;
mod find;
mod graphics;
mod grid;
mod history;
mod json;
mod links;
mod modes;
mod osc;
mod perform;
mod placeholder;
mod replay;
mod request;
mod row;
mod screen;
mod sgr;
mod snapshot;
mod style;
mod trace;

pub use cell::Cell;
pub use commands::Command;
pub use dartel_color::{Color, Palette, Rgb, SELECTION};
pub use find::{Finder, Fresh, Point, PromptClick, Seen, Selection, Span, Target, path_candidate};
pub use graphics::{Decode, Decoded, Picture, Tile};
pub use grid::{Grid, Scrolled, Stamp};
pub use history::Line;
pub use modes::Modes;
pub use placeholder::PLACEHOLDER;
pub use replay::{Mark, Replay};
pub use row::Row;
pub use style::{Attrs, Style, StyleId};
pub use trace::{Captured, InputLine, Stage};

use std::borrow::Cow;

use charset::Charset;
use commands::Commands;
use graphics::Graphics;
use links::Links;
use replay::Marks;
use request::Request;
use style::StyleTable;
use trace::Trace;

const MAX_SIZE: usize = (u16::MAX / 2) as usize;
const TAB_STOP: usize = 8;
const MAX_LINK_BYTES: usize = 4096;
const MAX_COMMAND_BYTES: usize = 4096;
const MAX_KEYBOARD_STACK: usize = 16;
const KEYBOARD_FLAGS: u16 = 0b1_1111;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ambiguous {
    #[default]
    Narrow,
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressState {
    Normal,
    Error,
    Indeterminate,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub state: ProgressState,
    pub value: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorView {
    pub line: usize,
    pub column: usize,
    pub shape: CursorShape,
    pub visible: bool,
    pub blinking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipboardQuery {
    bell_terminated: bool,
}

impl ClipboardQuery {
    #[must_use]
    pub fn reply(self, text: &str) -> Vec<u8> {
        let terminator: &[u8] = if self.bell_terminated {
            b"\x07"
        } else {
            b"\x1b\\"
        };
        [
            b"\x1b]52;c;".as_slice(),
            hc_internal::base64::encode(text.as_bytes()).as_slice(),
            terminator,
        ]
        .concat()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Click {
    #[default]
    Off,
    Arrows,
    Report,
}

impl Click {
    fn from_params(params: &[&[u8]]) -> Click {
        if params.contains(&b"click_events=1".as_slice()) {
            Click::Report
        } else if params
            .iter()
            .any(|param| matches!(*param, b"cl=line" | b"cl=m"))
        {
            Click::Arrows
        } else {
            Click::Off
        }
    }

    fn prompt_mark(self) -> &'static str {
        match self {
            Click::Off => "A",
            Click::Arrows => "A;cl=m",
            Click::Report => "A;click_events=1",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ClipboardReads {
    #[default]
    Ignored,
    Answered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Graphemes {
    #[default]
    Allowed,
    Refused,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cursor {
    line: usize,
    column: usize,
    pending_wrap: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Saved {
    cursor: Cursor,
    pen: Style,
    charsets: [Charset; 4],
    shift: usize,
    origin: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Pen {
    style: Style,
    interned: Style,
    id: StyleId,
    blank: StyleId,
    blank_background: Color,
    stale: bool,
    blank_stale: bool,
}

#[derive(Clone, Debug, Default)]
struct Outbox {
    reply: Vec<u8>,
    clipboard: Option<String>,
    title_changed: bool,
    bell: bool,
    progress_changed: bool,
    clipboard_query: Option<ClipboardQuery>,
    clipboard_reads: ClipboardReads,
    marks: Marks,
    request: Option<Request>,
    trace: Trace,
}

#[derive(Clone, Debug)]
pub struct Damage {
    lines: Vec<bool>,
    full: bool,
    shift: usize,
}

impl Damage {
    fn new(lines: usize) -> Damage {
        Damage {
            lines: vec![false; lines],
            full: true,
            shift: 0,
        }
    }

    #[inline]
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.full
    }

    #[inline]
    #[must_use]
    pub fn line(&self, line: usize) -> bool {
        self.full || self.lines.get(line).is_none_or(|dirty| *dirty)
    }

    #[inline]
    #[must_use]
    pub fn shift(&self) -> usize {
        self.shift
    }

    fn scroll(&mut self, count: usize) {
        if self.shift + count >= self.lines.len() {
            self.full = true;
            return;
        }
        self.lines.copy_within(count.., 0);
        let kept = self.lines.len() - count;
        self.lines[kept..].fill(true);
        self.shift += count;
    }
}

#[derive(Clone, Debug)]
pub struct Term {
    grid: Grid,
    inactive: Grid,
    cursor: Cursor,
    saved: Saved,
    inactive_saved: Saved,
    styles: StyleTable,
    pen: Pen,
    palette: Palette,
    base_palette: Palette,
    modes: Modes,
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    charsets: [Charset; 4],
    shift: usize,
    fast_print: bool,
    ambiguous: Ambiguous,
    graphemes: Graphemes,
    cluster: Option<(u16, u16)>,
    last_char: Option<char>,
    cursor_shape: CursorShape,
    base_shape: CursorShape,
    base_blink: bool,
    title: String,
    directory: Option<(String, String)>,
    running: bool,
    click: Click,
    input: u16,
    progress: Option<Progress>,
    status: Option<i32>,
    finished: u32,
    links: Links,
    commands: Commands,
    keyboard: Vec<u8>,
    inactive_keyboard: Vec<u8>,
    graphics: Graphics,
    outbox: Outbox,
    damage: Damage,
    display_offset: usize,
    slide: u32,
    history_limit: usize,
}

fn default_tabs(cols: usize) -> Vec<bool> {
    (0..cols).map(|column| column % TAB_STOP == 0).collect()
}

impl Term {
    #[must_use]
    pub fn new(lines: usize, cols: usize, history_limit: usize) -> Term {
        Term::with_palette(lines, cols, history_limit, Palette::default())
    }

    #[must_use]
    pub fn with_palette(lines: usize, cols: usize, history_limit: usize, palette: Palette) -> Term {
        let (lines, cols) = (lines.clamp(1, MAX_SIZE), cols.clamp(2, MAX_SIZE));
        Term {
            grid: Grid::new(lines, cols, history_limit),
            inactive: Grid::new(lines, cols, 0),
            cursor: Cursor::default(),
            saved: Saved::default(),
            inactive_saved: Saved::default(),
            styles: StyleTable::new(),
            pen: Pen::default(),
            palette: palette.clone(),
            base_palette: palette,
            modes: Modes::default(),
            top: 0,
            bottom: lines - 1,
            tabs: default_tabs(cols),
            charsets: [Charset::default(); 4],
            shift: 0,
            fast_print: true,
            ambiguous: Ambiguous::Narrow,
            graphemes: Graphemes::Allowed,
            cluster: None,
            last_char: None,
            cursor_shape: CursorShape::default(),
            base_shape: CursorShape::default(),
            base_blink: false,
            title: String::new(),
            directory: None,
            running: false,
            click: Click::Off,
            input: 0,
            progress: None,
            status: None,
            finished: 0,
            links: Links::default(),
            commands: Commands::default(),
            keyboard: Vec::new(),
            inactive_keyboard: Vec::new(),
            graphics: Graphics::default(),
            outbox: Outbox::default(),
            damage: Damage::new(lines),
            display_offset: 0,
            slide: 0,
            history_limit,
        }
    }

    pub fn resize(&mut self, lines: usize, cols: usize) {
        self.resize_view(lines, cols);
        self.rewrap();
    }

    pub fn resize_view(&mut self, lines: usize, cols: usize) {
        let (lines, cols) = (lines.clamp(1, MAX_SIZE), cols.clamp(2, MAX_SIZE));
        if (lines, cols) == (self.lines(), self.cols()) {
            return;
        }
        let alternate = self.modes.contains(Modes::ALTERNATE);
        let last = self.grid.total() - 1 - self.display_offset;
        (self.cursor.line, self.cursor.column) = self.grid.resize(
            lines,
            cols,
            (self.cursor.line, self.cursor.column),
            !alternate,
        );
        self.cursor.pending_wrap = false;
        self.cluster = None;
        (
            self.inactive_saved.cursor.line,
            self.inactive_saved.cursor.column,
        ) = self.inactive.resize(
            lines,
            cols,
            (
                self.inactive_saved
                    .cursor
                    .line
                    .min(self.inactive.lines() - 1),
                self.inactive_saved.cursor.column,
            ),
            alternate,
        );
        self.saved.cursor.line = self.saved.cursor.line.min(lines - 1);
        self.saved.cursor.column = self.saved.cursor.column.min(cols - 1);
        self.top = 0;
        self.bottom = lines - 1;
        self.tabs = default_tabs(cols);
        self.display_offset = self
            .grid
            .refresh_view(last, self.display_offset)
            .min(self.grid.history());
        self.slide = 0;
        self.damage = Damage::new(lines);
    }

    pub fn rewrap(&mut self) {
        if self.is_stale() {
            self.display_offset = self
                .grid
                .refresh_all(self.display_offset)
                .min(self.grid.history());
            self.inactive.refresh_all(0);
            self.damage.full = true;
        }
    }

    pub fn pack(&mut self, count: usize) -> bool {
        self.primary_mut().pack_recent(count)
    }

    #[must_use]
    pub fn is_stale(&self) -> bool {
        self.grid.is_stale() || self.inactive.is_stale()
    }

    #[inline]
    #[must_use]
    pub fn lines(&self) -> usize {
        self.grid.lines()
    }

    #[inline]
    #[must_use]
    pub fn cols(&self) -> usize {
        self.grid.cols()
    }

    #[inline]
    #[must_use]
    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    fn visible_line(&self, line: usize) -> Line<'_> {
        self.grid
            .absolute(self.grid.history() - self.display_offset + line)
    }

    #[inline]
    #[must_use]
    pub fn visible_row(&self, line: usize) -> Cow<'_, Row> {
        self.visible_line(line).row()
    }

    #[inline]
    #[must_use]
    pub fn visible_lines(&self) -> usize {
        self.lines() + usize::from(self.slide() > 0)
    }

    #[inline]
    #[must_use]
    pub fn first_whole_line(&self) -> usize {
        self.grid.history() - self.display_offset + usize::from(self.slide() > 0)
    }

    #[inline]
    #[must_use]
    pub fn style(&self, id: StyleId) -> Style {
        self.styles.get(id)
    }

    #[inline]
    #[must_use]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = palette.clone();
        self.base_palette = palette;
        self.damage.full = true;
    }

    #[inline]
    #[must_use]
    pub fn modes(&self) -> Modes {
        self.modes
    }

    pub fn set_default_cursor(&mut self, shape: CursorShape, blinking: bool) {
        if self.cursor_shape == self.base_shape
            && self.modes.contains(Modes::CURSOR_BLINK) == self.base_blink
        {
            self.cursor_shape = shape;
            self.modes.set(Modes::CURSOR_BLINK, blinking);
        }
        self.base_shape = shape;
        self.base_blink = blinking;
    }

    pub fn set_ambiguous(&mut self, ambiguous: Ambiguous) {
        self.ambiguous = ambiguous;
    }

    pub fn set_grapheme_clusters(&mut self, allowed: bool) {
        if allowed {
            self.graphemes = Graphemes::Allowed;
        } else {
            self.graphemes = Graphemes::Refused;
            self.modes.set(Modes::GRAPHEME, false);
        }
    }

    #[must_use]
    pub fn cursor(&self) -> CursorView {
        CursorView {
            line: self.cursor.line + self.display_offset,
            column: self.cursor.column,
            shape: self.cursor_shape,
            visible: self.modes.contains(Modes::CURSOR_VISIBLE)
                && self.cursor.line + self.display_offset < self.visible_lines(),
            blinking: self.modes.contains(Modes::CURSOR_BLINK),
        }
    }

    #[inline]
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub fn directory(&self) -> Option<(&str, &str)> {
        self.directory
            .as_ref()
            .map(|(host, path)| (host.as_str(), path.as_str()))
    }

    #[must_use]
    pub fn running(&self) -> bool {
        self.running
    }

    #[must_use]
    pub fn progress(&self) -> Option<Progress> {
        self.progress
    }

    #[must_use]
    pub fn last_status(&self) -> Option<i32> {
        self.status
    }

    #[must_use]
    pub fn finished(&self) -> u32 {
        self.finished
    }

    #[must_use]
    pub fn link(&self, id: u16) -> Option<&str> {
        self.links.get(id)
    }

    #[inline]
    #[must_use]
    pub fn keyboard(&self) -> u8 {
        self.keyboard.last().copied().unwrap_or(0)
    }

    pub fn take_title_change(&mut self) -> bool {
        std::mem::take(&mut self.outbox.title_changed)
    }

    pub fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.outbox.bell)
    }

    pub fn take_progress_change(&mut self) -> bool {
        std::mem::take(&mut self.outbox.progress_changed)
    }

    pub fn take_clipboard(&mut self) -> Option<String> {
        self.outbox.clipboard.take()
    }

    pub fn set_clipboard_read(&mut self, allowed: bool) {
        if allowed {
            self.outbox.clipboard_reads = ClipboardReads::Answered;
        } else {
            self.outbox.clipboard_reads = ClipboardReads::Ignored;
            self.outbox.clipboard_query = None;
        }
    }

    pub fn take_clipboard_query(&mut self) -> Option<ClipboardQuery> {
        self.outbox.clipboard_query.take()
    }

    pub fn take_reply(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.outbox.reply)
    }

    #[inline]
    #[must_use]
    pub fn damage(&self) -> &Damage {
        &self.damage
    }

    pub fn reset_damage(&mut self) {
        self.damage.lines.fill(false);
        self.damage.full = false;
        self.damage.shift = 0;
    }

    #[inline]
    #[must_use]
    pub fn display_offset(&self) -> usize {
        self.display_offset
    }

    #[inline]
    #[must_use]
    pub fn slide(&self) -> u32 {
        if self.display_offset == 0 {
            0
        } else {
            self.slide
        }
    }

    pub fn scroll_display(&mut self, delta: isize) -> bool {
        self.scroll_pixels(delta.saturating_mul(self.graphics.cell()[1] as isize))
    }

    pub fn scroll_pixels(&mut self, delta: isize) -> bool {
        let height = usize::from(self.graphics.cell()[1]);
        let above = (self.display_offset * height - self.slide() as usize)
            .saturating_add_signed(delta)
            .min(self.grid.history() * height);
        let offset = above.div_ceil(height);
        self.move_view(offset, (offset * height - above) as u32)
    }

    pub fn scroll_to(&mut self, offset: usize) -> bool {
        self.move_view(offset.min(self.grid.history()), 0)
    }

    pub fn reset_display(&mut self) {
        self.scroll_to(0);
    }

    fn move_view(&mut self, offset: usize, slide: u32) -> bool {
        let before = (self.display_offset, self.slide());
        self.damage.full |= offset != self.display_offset;
        (self.display_offset, self.slide) = (offset, slide);
        (offset, slide) != before
    }
}
