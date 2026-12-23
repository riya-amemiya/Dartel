use std::collections::HashMap;
use std::mem;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dartel_render::{Form, Line, MONOSPACE, PROPORTIONAL, Preedit};
use dartel_term::{Picture, Rgb};
use winit::event::{ElementState, Ime, KeyEvent, MouseScrollDelta};
use winit::keyboard::{Key as Logical, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Theme as Appearance};

use super::text::{Caret, after, before, single, word_after, word_before};
use crate::clipboard;

const BODY: f32 = 13.0;
const SMALL: f32 = 10.5;
const HEADING: f32 = 18.0;
const MONO: f32 = 12.5;
const INTERACT: f32 = 18.0;
const GAP: [f32; 2] = [8.0, 3.0];
const MARGIN: f32 = 8.0;
const PAD: f32 = 4.0;
const BAR: f32 = 10.0;
const THUMB: f32 = 16.0;
const NUMBER: f32 = 40.0;
const COMBO: [f32; 2] = [100.0, 200.0];
const BOX: f32 = 14.0;
const SWATCH: [f32; 2] = [40.0, 18.0];
const SQUARE: f32 = 160.0;
const STRIP: f32 = 14.0;
const LINE_SCROLL: f32 = 50.0;
const SLOP: f32 = 3.0;
const BLINK: Duration = Duration::from_millis(500);
const CHECK: &str = "\u{2713}";
const OPEN: &str = "\u{25BC}";

pub(super) struct Theme {
    pub panel: Rgb,
    field: Rgb,
    text: Rgb,
    control: Rgb,
    strong: Rgb,
    weak: Rgb,
    button: Rgb,
    hovered: Rgb,
    pressed: Rgb,
    stroke: Rgb,
    hover_stroke: Rgb,
    separator: Rgb,
    selection: Rgb,
    focus: Rgb,
    pub error: Rgb,
    pub warning: Rgb,
}

const fn gray(level: u8) -> Rgb {
    Rgb::new(level, level, level)
}

const DARK: Theme = Theme {
    panel: gray(27),
    field: gray(10),
    text: gray(140),
    control: gray(180),
    strong: gray(255),
    weak: gray(100),
    button: gray(60),
    hovered: gray(70),
    pressed: gray(55),
    stroke: gray(60),
    hover_stroke: gray(150),
    separator: gray(60),
    selection: Rgb::new(0, 92, 128),
    focus: Rgb::new(192, 222, 255),
    error: Rgb::new(255, 0, 0),
    warning: Rgb::new(255, 143, 0),
};

const LIGHT: Theme = Theme {
    panel: gray(248),
    field: gray(255),
    text: gray(80),
    control: gray(60),
    strong: gray(0),
    weak: gray(150),
    button: gray(230),
    hovered: gray(220),
    pressed: gray(165),
    stroke: gray(190),
    hover_stroke: gray(105),
    separator: gray(190),
    selection: Rgb::new(144, 209, 255),
    focus: Rgb::new(0, 83, 125),
    error: Rgb::new(255, 0, 0),
    warning: Rgb::new(255, 100, 0),
};

pub(super) fn theme(appearance: Option<Appearance>) -> &'static Theme {
    match appearance {
        Some(Appearance::Light) => &LIGHT,
        _ => &DARK,
    }
}

fn rgba(color: Rgb) -> [u8; 4] {
    [color.r, color.g, color.b, u8::MAX]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Id(pub &'static str, pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    Key {
        key: Key,
        shift: bool,
        word: bool,
        line: bool,
    },
    Text(String),
    Preedit(Preedit),
    Wait(u64),
    Paste(String),
    Copy,
    Cut,
    SelectAll,
}

impl Event {
    fn leaves(&self) -> bool {
        matches!(
            self,
            Event::Key {
                key: Key::Enter | Key::Escape | Key::Tab,
                ..
            }
        )
    }
}

#[derive(Default)]
pub(super) struct Input {
    pointer: Option<[f32; 2]>,
    press: Option<[f32; 2]>,
    release: bool,
    held: bool,
    wheel: f32,
    events: Vec<Event>,
}

fn named(key: &Logical) -> Option<Key> {
    let Logical::Named(named) = key else {
        return None;
    };
    Some(match named {
        NamedKey::Enter => Key::Enter,
        NamedKey::Escape => Key::Escape,
        NamedKey::Tab => Key::Tab,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        _ => return None,
    })
}

fn letter(event: &KeyEvent) -> Option<char> {
    if let Logical::Character(text) = &event.logical_key
        && let Some(c) = text.chars().next().filter(char::is_ascii_alphabetic)
    {
        return Some(c.to_ascii_lowercase());
    }
    match event.physical_key {
        PhysicalKey::Code(KeyCode::KeyA) => Some('a'),
        PhysicalKey::Code(KeyCode::KeyC) => Some('c'),
        PhysicalKey::Code(KeyCode::KeyV) => Some('v'),
        PhysicalKey::Code(KeyCode::KeyX) => Some('x'),
        _ => None,
    }
}

fn printable(c: char) -> bool {
    !c.is_control() && !('\u{E000}'..='\u{F8FF}').contains(&c)
}

impl Input {
    fn waiting(&self) -> Option<usize> {
        self.events
            .iter()
            .position(|event| matches!(event, Event::Wait(_)))
    }

    pub(super) fn batch(&mut self) -> Input {
        let end = self.waiting().unwrap_or(self.events.len());
        let end = self.events[..end]
            .iter()
            .position(Event::leaves)
            .map_or(end, |index| index + 1);
        Input {
            pointer: self.pointer,
            press: self.press.take(),
            release: mem::take(&mut self.release),
            held: self.held,
            wheel: mem::take(&mut self.wheel),
            events: self.events.drain(..end).collect(),
        }
    }

    pub(super) fn ready(&self) -> bool {
        !self.events.is_empty() && self.waiting() != Some(0)
    }

    pub(super) fn wait(&mut self, paste: u64) {
        self.events.push(Event::Wait(paste));
    }

    pub(super) fn waits(&self, paste: u64) -> bool {
        self.events.contains(&Event::Wait(paste))
    }

    pub(super) fn fill(&mut self, paste: u64, text: Option<String>) {
        if let Some(index) = self
            .events
            .iter()
            .position(|event| *event == Event::Wait(paste))
        {
            self.events.splice(index..=index, text.map(Event::Paste));
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn copy(&mut self) {
        self.events.push(Event::Copy);
    }

    pub(super) fn point(&mut self, pointer: Option<[f32; 2]>) {
        self.pointer = pointer;
    }

    pub(super) fn button(&mut self, state: ElementState) {
        if state.is_pressed() {
            self.press = self.pointer;
            self.held = true;
            self.events
                .truncate(self.waiting().unwrap_or(self.events.len()));
        } else {
            self.release = true;
            self.held = false;
        }
    }

    pub(super) fn scroll(&mut self, delta: MouseScrollDelta, scale: f32) {
        self.wheel += match delta {
            MouseScrollDelta::LineDelta(_, lines) => lines * LINE_SCROLL * scale,
            MouseScrollDelta::PixelDelta(position) => position.y as f32,
        };
    }

    pub(super) fn key(&mut self, event: &KeyEvent, modifiers: ModifiersState) -> bool {
        if !event.state.is_pressed() {
            return false;
        }
        let mac = cfg!(target_os = "macos");
        let command = if mac {
            modifiers.super_key()
        } else {
            modifiers.control_key()
        };
        if command && let Some(letter) = letter(event) {
            match letter {
                'a' => self.events.push(Event::SelectAll),
                'c' => self.events.push(Event::Copy),
                'x' => self.events.push(Event::Cut),
                'v' => return true,
                _ => {}
            }
            return false;
        }
        if let Some(key) = named(&event.logical_key) {
            self.events.push(Event::Key {
                key,
                shift: modifiers.shift_key(),
                word: if mac {
                    modifiers.alt_key()
                } else {
                    modifiers.control_key()
                },
                line: mac && modifiers.super_key(),
            });
            return false;
        }
        if !modifiers.control_key()
            && !modifiers.super_key()
            && let Some(text) = event
                .text
                .as_deref()
                .or_else(|| event.logical_key.to_text())
            && !text.is_empty()
            && text.chars().all(printable)
        {
            self.events.push(Event::Text(text.to_string()));
        }
        false
    }

    pub(super) fn ime(&mut self, ime: &Ime) {
        match ime {
            Ime::Preedit(text, range) => self
                .events
                .push(Event::Preedit(Preedit::new(text.clone(), *range))),
            Ime::Commit(text) => {
                self.events.push(Event::Preedit(Preedit::default()));
                self.events.push(Event::Text(text.clone()));
            }
            Ime::Enabled | Ime::Disabled => {}
        }
    }

    fn escaped(&self) -> bool {
        self.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    ..
                }
            )
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    id: Id,
    origin: [f32; 2],
    start: f64,
    moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leave {
    Done,
    Cancel,
}

pub(super) struct Board {
    focus: Option<Id>,
    lost: Vec<Id>,
    leaving: Vec<Id>,
    claimed: bool,
    next: Option<Id>,
    arriving: Option<Id>,
    caret: Caret,
    scroll: f32,
    selecting: bool,
    preedit: Preedit,
    active: Option<Id>,
    drag: Option<Drag>,
    popup: Option<Id>,
    cover: Option<[f32; 4]>,
    popup_scroll: f32,
    offset: f32,
    content: f32,
    widths: HashMap<&'static str, f32>,
    unsettled: bool,
    order: Vec<Id>,
    ordering: Vec<Id>,
    numbers: HashMap<Id, String>,
    hsv: [f32; 3],
    shade: Option<(u32, u32, Arc<Picture>)>,
    hues: Option<([u32; 2], Arc<Picture>)>,
    blink: Instant,
    count: usize,
    pub(super) cursor: CursorIcon,
    pub(super) ime: Option<[f32; 4]>,
}

impl Default for Board {
    fn default() -> Board {
        Board {
            focus: None,
            lost: Vec::new(),
            leaving: Vec::new(),
            claimed: false,
            next: None,
            arriving: None,
            caret: Caret::default(),
            scroll: 0.0,
            selecting: false,
            preedit: Preedit::default(),
            active: None,
            drag: None,
            popup: None,
            cover: None,
            popup_scroll: 0.0,
            offset: 0.0,
            content: 0.0,
            widths: HashMap::new(),
            unsettled: false,
            order: Vec::new(),
            ordering: Vec::new(),
            numbers: HashMap::new(),
            hsv: [0.0; 3],
            shade: None,
            hues: None,
            blink: Instant::now(),
            count: 0,
            cursor: CursorIcon::Default,
            ime: None,
        }
    }
}

impl Board {
    pub(super) fn unsettled(&mut self) -> bool {
        mem::take(&mut self.unsettled)
    }

    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.ime?;
        let elapsed = self.blink.elapsed().as_millis() / BLINK.as_millis();
        self.blink
            .checked_add(BLINK * (u32::try_from(elapsed).ok()? + 1))
    }

    fn take_focus(&mut self, id: Id) {
        if let Some(old) = self.focus.replace(id)
            && old != id
        {
            self.lost.push(old);
            self.preedit.clear();
        }
        self.claimed = true;
        self.blink = Instant::now();
    }

    fn close(&mut self) {
        self.popup = None;
        self.cover = None;
        self.popup_scroll = 0.0;
        self.shade = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Font {
    Body,
    Small,
    Heading,
    Mono,
}

#[derive(Clone, Copy)]
struct Region {
    left: f32,
    right: f32,
    x: f32,
    y: f32,
    bottom: f32,
    used: f32,
    horizontal: bool,
}

impl Region {
    fn new(left: f32, right: f32, top: f32, horizontal: bool) -> Region {
        Region {
            left,
            right,
            x: left,
            y: top,
            bottom: top,
            used: left,
            horizontal,
        }
    }
}

#[derive(Clone, Copy)]
struct Grid {
    width: f32,
    widest: f32,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Grip {
    #[default]
    Free,
    Held,
    Clicked,
}

#[derive(Clone, Copy, Default)]
struct Response {
    hovered: bool,
    pressed: bool,
    grip: Grip,
}

impl Response {
    fn held(self) -> bool {
        self.grip == Grip::Held
    }

    fn clicked(self) -> bool {
        self.grip == Grip::Clicked
    }
}

fn inside(rect: [f32; 4], point: [f32; 2]) -> bool {
    point[0] >= rect[0]
        && point[0] < rect[0] + rect[2]
        && point[1] >= rect[1]
        && point[1] < rect[1] + rect[3]
}

fn pixels(rect: [f32; 4]) -> [i32; 4] {
    let left = rect[0].round() as i32;
    let top = rect[1].round() as i32;
    [
        left,
        top,
        (rect[0] + rect[2]).round() as i32 - left,
        (rect[1] + rect[3]).round() as i32 - top,
    ]
}

fn meet(first: [f32; 4], second: [f32; 4]) -> [f32; 4] {
    let left = first[0].max(second[0]);
    let top = first[1].max(second[1]);
    [
        left,
        top,
        ((first[0] + first[2]).min(second[0] + second[2]) - left).max(0.0),
        ((first[1] + first[3]).min(second[1] + second[3]) - top).max(0.0),
    ]
}

fn hsv(rgb: Rgb) -> [f32; 3] {
    let [r, g, b] = [rgb.r, rgb.g, rgb.b].map(|channel| f32::from(channel) / 255.0);
    let high = r.max(g).max(b);
    let range = high - r.min(g).min(b);
    let hue = if range <= 0.0 {
        0.0
    } else if r >= g && r >= b {
        ((g - b) / range).rem_euclid(6.0)
    } else if g >= b {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    [
        hue / 6.0,
        if high <= 0.0 { 0.0 } else { range / high },
        high,
    ]
}

fn rgb([hue, saturation, value]: [f32; 3]) -> Rgb {
    let sector = (hue.rem_euclid(1.0) * 6.0).min(5.999_999);
    let fraction = sector.fract();
    let [p, q, t] = [
        value * (1.0 - saturation),
        value * (1.0 - saturation * fraction),
        value * (1.0 - saturation * (1.0 - fraction)),
    ];
    let [r, g, b] = match sector as u8 {
        0 => [value, t, p],
        1 => [q, value, p],
        2 => [p, value, t],
        3 => [p, q, value],
        4 => [t, p, value],
        _ => [value, p, q],
    };
    let channel = |value: f32| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    Rgb::new(channel(r), channel(g), channel(b))
}

fn paint(width: u32, height: u32, color: impl Fn(u32, u32) -> Rgb) -> Arc<Picture> {
    Arc::new(Picture {
        serial: 0,
        width,
        height,
        pixels: (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| rgba(color(x, y)))
            .collect(),
    })
}

fn fraction(position: u32, length: u32) -> f32 {
    position as f32 / length.saturating_sub(1).max(1) as f32
}

fn rounded(value: f64, decimals: usize) -> f64 {
    let factor = 10_f64.powi(decimals as i32);
    (value * factor).round() / factor
}

fn shown(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

pub(super) struct Ui<'a> {
    form: &'a mut Form,
    board: &'a mut Board,
    input: &'a Input,
    theme: &'static Theme,
    scale: f32,
    size: [f32; 2],
    region: Region,
    clip: [f32; 4],
    grid: Option<Grid>,
    enabled: bool,
    raised: bool,
}

pub(super) fn run(
    form: &mut Form,
    board: &mut Board,
    input: &Input,
    theme: &'static Theme,
    scale: f32,
    size: [f32; 2],
    draw: impl FnOnce(&mut Ui),
) {
    board.claimed = false;
    board.leaving = mem::take(&mut board.lost);
    board.arriving = board.next.take();
    board.count = 0;
    board.cursor = CursorIcon::Default;
    board.ime = None;
    form.clip(None);
    form.raise(false);
    let mut ui = Ui {
        form,
        board,
        input,
        theme,
        scale,
        size,
        region: Region::new(0.0, size[0], 0.0, false),
        clip: [0.0, 0.0, size[0], size[1]],
        grid: None,
        enabled: true,
        raised: false,
    };
    draw(&mut ui);
    let board = ui.board;
    if input.press.is_some()
        && !board.claimed
        && let Some(focus) = board.focus.take()
    {
        board.lost.push(focus);
        board.preedit.clear();
    }
    if input.release {
        board.active = None;
        board.drag = None;
        board.selecting = false;
    }
    if board
        .focus
        .is_some_and(|focus| !board.ordering.contains(&focus))
    {
        board.focus = None;
        board.preedit.clear();
    }
    board.order = mem::take(&mut board.ordering);
    board.unsettled |= !board.lost.is_empty() || board.next.is_some();
}

impl Ui<'_> {
    fn px(&self, points: f32) -> f32 {
        points * self.scale
    }

    fn interact_height(&self) -> f32 {
        self.px(INTERACT)
            .max(self.line(Font::Body).height + self.px(2.0))
    }

    fn style(&self, font: Font) -> (usize, f32) {
        match font {
            Font::Body => (PROPORTIONAL, self.px(BODY)),
            Font::Small => (PROPORTIONAL, self.px(SMALL)),
            Font::Heading => (PROPORTIONAL, self.px(HEADING)),
            Font::Mono => (MONOSPACE, self.px(MONO)),
        }
    }

    fn line(&self, font: Font) -> Line {
        let (family, size) = self.style(font);
        self.form.line(family, size)
    }

    fn measure(&mut self, text: &str, font: Font) -> f32 {
        let (family, size) = self.style(font);
        self.form.width(text, family, size)
    }

    fn write(&mut self, at: [f32; 2], height: f32, text: &str, font: Font, color: Rgb) -> f32 {
        let (family, size) = self.style(font);
        let line = self.form.line(family, size);
        let baseline = at[1] + (height - line.height) / 2.0 + line.ascent;
        self.form
            .text([at[0], baseline], text, family, size, rgba(color))
    }

    fn fill(&mut self, rect: [f32; 4], color: Rgb) {
        self.form.fill(pixels(rect), rgba(color));
    }

    fn outline(&mut self, rect: [f32; 4], color: Rgb) {
        let [left, top, width, height] = pixels(rect);
        let stroke = (self.scale.round() as i32).max(1);
        for edge in [
            [left, top, width, stroke],
            [left, top + height - stroke, width, stroke],
            [left, top, stroke, height],
            [left + width - stroke, top, stroke, height],
        ] {
            self.form.fill(edge, rgba(color));
        }
    }

    fn set_clip(&mut self, clip: [f32; 4]) {
        self.clip = clip;
        self.form.clip(Some(pixels(clip)));
    }

    fn auto(&mut self) -> Id {
        self.board.count += 1;
        Id("auto", self.board.count)
    }

    fn hit(&self, rect: [f32; 4], point: [f32; 2]) -> bool {
        inside(rect, point)
            && inside(self.clip, point)
            && (self.raised || !self.board.cover.is_some_and(|cover| inside(cover, point)))
    }

    fn interact(&mut self, id: Id, rect: [f32; 4]) -> Response {
        if !self.enabled {
            return Response::default();
        }
        let pressed = self.input.press.is_some_and(|point| self.hit(rect, point));
        if pressed {
            self.board.active = Some(id);
        }
        let active = self.board.active == Some(id);
        let hovered = self
            .input
            .pointer
            .is_some_and(|point| self.hit(rect, point))
            && (active || self.board.active.is_none());
        let grip = if active && self.input.held {
            Grip::Held
        } else if active && self.input.release && hovered {
            Grip::Clicked
        } else {
            Grip::Free
        };
        Response {
            hovered,
            pressed,
            grip,
        }
    }

    fn allocate(&mut self, [width, height]: [f32; 2]) -> [f32; 4] {
        let interact = self.interact_height();
        let gap = [self.px(GAP[0]), self.px(GAP[1])];
        let region = &mut self.region;
        let rect = if region.horizontal {
            let rect = [
                region.x,
                region.y + ((interact - height) / 2.0).max(0.0),
                width,
                height,
            ];
            region.x += width + gap[0];
            rect
        } else {
            let rect = [region.left, region.y, width, height];
            region.y += height + gap[1];
            rect
        };
        region.bottom = region.bottom.max(rect[1] + height);
        region.used = region.used.max(rect[0] + width);
        rect
    }

    fn room(&self) -> f32 {
        let start = if self.region.horizontal {
            self.region.x
        } else {
            self.region.left
        };
        (self.region.right - start).max(0.0)
    }

    pub(super) fn horizontal<R>(&mut self, draw: impl FnOnce(&mut Ui) -> R) -> R {
        let parent = self.region;
        let start = if parent.horizontal {
            parent.x
        } else {
            parent.left
        };
        self.region = Region::new(start, parent.right, parent.y, true);
        let result = draw(self);
        let inner = self.region;
        self.region = parent;
        self.allocate([inner.used - start, inner.bottom - parent.y]);
        result
    }

    pub(super) fn enabled<R>(&mut self, enabled: bool, draw: impl FnOnce(&mut Ui) -> R) -> R {
        let outer = self.enabled;
        self.enabled &= enabled;
        let result = draw(self);
        self.enabled = outer;
        result
    }

    pub(super) fn theme(&self) -> &'static Theme {
        self.theme
    }

    pub(super) fn space(&mut self, points: f32) {
        let space = self.px(points);
        if self.region.horizontal {
            self.region.x += space;
        } else {
            self.region.y += space;
            self.region.bottom = self.region.bottom.max(self.region.y);
        }
    }

    pub(super) fn grid(&mut self, id: &'static str, draw: impl FnOnce(&mut Ui)) {
        let width = self.board.widths.get(id).copied().unwrap_or(0.0);
        let outer = self.grid.replace(Grid { width, widest: 0.0 });
        draw(self);
        if let Some(grid) = std::mem::replace(&mut self.grid, outer)
            && (grid.widest - width).abs() > 0.5
        {
            self.board.widths.insert(id, grid.widest);
            self.board.unsettled = true;
        }
    }

    pub(super) fn row<R>(&mut self, label: &str, draw: impl FnOnce(&mut Ui) -> R) -> R {
        let measured = self.measure(label, Font::Body);
        let column = match &mut self.grid {
            Some(grid) => {
                grid.widest = grid.widest.max(measured);
                grid.width
            }
            None => measured,
        };
        let parent = self.region;
        let content = parent.left + column + self.px(GAP[0]);
        self.region = Region::new(content, parent.right, parent.y, false);
        let result = draw(self);
        let inner = self.region;
        self.region = parent;
        let interact = self.interact_height();
        let rect = self.allocate([
            inner.used - parent.left,
            (inner.bottom - parent.y).max(interact),
        ]);
        if !label.is_empty() {
            self.write(
                [rect[0], rect[1]],
                interact,
                label,
                Font::Body,
                self.theme.text,
            );
        }
        result
    }

    pub(super) fn heading(&mut self, text: &str) {
        let height = self.line(Font::Heading).height;
        let width = self.measure(text, Font::Heading);
        let rect = self.allocate([width, height]);
        self.write(
            [rect[0], rect[1]],
            height,
            text,
            Font::Heading,
            self.theme.strong,
        );
    }

    fn paragraph(&mut self, text: &str, font: Font, color: Rgb) {
        let (family, size) = self.style(font);
        let room = self.room();
        let lines = self.form.wrap(text, family, size, room);
        let line = self.line(font);
        let widths: Vec<f32> = lines
            .iter()
            .map(|range| self.form.width(&text[range.clone()], family, size))
            .collect();
        let width = widths.iter().copied().fold(0.0, f32::max);
        let height = if font == Font::Body && lines.len() == 1 {
            self.interact_height()
        } else {
            line.height * lines.len() as f32
        };
        let rect = self.allocate([width, height]);
        let row = height / lines.len() as f32;
        for (index, range) in lines.into_iter().enumerate() {
            self.write(
                [rect[0], rect[1] + row * index as f32],
                row,
                &text[range],
                font,
                color,
            );
        }
    }

    pub(super) fn label(&mut self, text: &str) {
        self.paragraph(text, Font::Body, self.theme.text);
    }

    pub(super) fn tinted(&mut self, text: &str, color: Rgb) {
        self.paragraph(text, Font::Body, color);
    }

    pub(super) fn note(&mut self, text: &str) {
        self.paragraph(text, Font::Small, self.theme.weak);
    }

    fn frame(&mut self, rect: [f32; 4], response: Response) {
        let fill = if !self.enabled {
            self.theme.button
        } else if response.held() {
            self.theme.pressed
        } else if response.hovered {
            self.theme.hovered
        } else {
            self.theme.button
        };
        self.fill(rect, fill);
        if response.hovered || response.held() {
            self.outline(rect, self.theme.hover_stroke);
        }
    }

    fn ink(&self, response: Response) -> Rgb {
        if !self.enabled {
            self.theme.weak
        } else if response.hovered || response.held() {
            self.theme.strong
        } else {
            self.theme.control
        }
    }

    fn press_button(&mut self, text: &str, small: bool) -> bool {
        let id = self.auto();
        let width = self.measure(text, Font::Body) + 2.0 * self.px(PAD);
        let height = if small {
            self.line(Font::Body).height
        } else {
            self.interact_height()
        };
        let rect = self.allocate([width, height]);
        let response = self.interact(id, rect);
        self.frame(rect, response);
        let ink = self.ink(response);
        self.write(
            [rect[0] + self.px(PAD), rect[1]],
            height,
            text,
            Font::Body,
            ink,
        );
        response.clicked()
    }

    pub(super) fn button(&mut self, text: &str) -> bool {
        self.press_button(text, false)
    }

    pub(super) fn small_button(&mut self, text: &str) -> bool {
        self.press_button(text, true)
    }

    pub(super) fn checkbox(&mut self, on: &mut bool, text: &str) -> bool {
        let id = self.auto();
        let side = self.px(BOX);
        let spacing = self.px(PAD);
        let width = side + spacing + self.measure(text, Font::Body);
        let height = self.interact_height();
        let rect = self.allocate([width, height]);
        let response = self.interact(id, rect);
        if response.clicked() {
            *on = !*on;
        }
        let square = [rect[0], rect[1] + (height - side) / 2.0, side, side];
        self.frame(square, response);
        let ink = self.ink(response);
        if *on {
            let mark = self.measure(CHECK, Font::Body);
            self.write(
                [square[0] + (side - mark) / 2.0, square[1]],
                side,
                CHECK,
                Font::Body,
                ink,
            );
        }
        self.write(
            [rect[0] + side + spacing, rect[1]],
            height,
            text,
            Font::Body,
            ink,
        );
        response.clicked()
    }

    fn popup_rect(&self, under: [f32; 4], size: [f32; 2]) -> [f32; 4] {
        let gap = self.px(GAP[1]);
        let below = under[1] + under[3] + gap;
        let top = if below + size[1] <= self.size[1] {
            below
        } else {
            (under[1] - gap - size[1]).max(0.0)
        };
        let left = under[0].min(self.size[0] - size[0]).max(0.0);
        [left, top, size[0], size[1]]
    }

    fn raise(&mut self, popup: [f32; 4]) -> [f32; 4] {
        let clip = self.clip;
        self.board.cover = Some(popup);
        self.raised = true;
        self.form.raise(true);
        self.set_clip([0.0, 0.0, self.size[0], self.size[1]]);
        self.fill(popup, self.theme.panel);
        self.outline(popup, self.theme.stroke);
        clip
    }

    fn lower(&mut self, clip: [f32; 4]) {
        self.raised = false;
        self.form.raise(false);
        self.set_clip(clip);
    }

    fn dismissed(&self, popup: [f32; 4], opener: [f32; 4]) -> bool {
        self.input.escaped()
            || self
                .input
                .press
                .is_some_and(|point| !inside(popup, point) && !inside(opener, point))
    }

    pub(super) fn combo(
        &mut self,
        text: &str,
        items: &[&str],
        selected: Option<usize>,
        size: Option<[f32; 2]>,
    ) -> Option<usize> {
        let id = self.auto();
        let [width, limit] = size.unwrap_or(COMBO).map(|points| self.px(points));
        let height = self.interact_height();
        let rect = self.allocate([width, height]);
        let response = self.interact(id, rect);
        if response.clicked() {
            if self.board.popup == Some(id) {
                self.board.close();
            } else {
                self.board.close();
                self.board.popup = Some(id);
                let total = height * selected.map_or(0, |index| index + 1) as f32;
                self.board.popup_scroll = (total - limit).max(0.0);
            }
        }
        self.frame(rect, response);
        let ink = self.ink(response);
        let pad = self.px(PAD);
        let mark = self.measure(OPEN, Font::Small);
        let clip = self.clip;
        self.set_clip(meet(
            clip,
            [rect[0], rect[1], rect[2] - mark - 2.0 * pad, rect[3]],
        ));
        self.write([rect[0] + pad, rect[1]], height, text, Font::Body, ink);
        self.set_clip(clip);
        self.write(
            [rect[0] + rect[2] - mark - pad, rect[1]],
            height,
            OPEN,
            Font::Small,
            ink,
        );
        if self.board.popup != Some(id) || !self.enabled {
            return None;
        }
        let total = height * items.len() as f32 + 2.0 * pad;
        let popup = self.popup_rect(rect, [width, total.min(limit)]);
        let range = (total - popup[3]).max(0.0);
        if self.input.pointer.is_some_and(|point| inside(popup, point)) {
            self.board.popup_scroll -= self.input.wheel;
        }
        self.board.popup_scroll = self.board.popup_scroll.clamp(0.0, range);
        let clip = self.raise(popup);
        self.set_clip(popup);
        let mut chosen = None;
        let first = popup[1] + pad - self.board.popup_scroll;
        for (index, item) in items.iter().enumerate() {
            let line = [popup[0], first + height * index as f32, popup[2], height];
            if line[1] + line[3] < popup[1] || line[1] > popup[1] + popup[3] {
                continue;
            }
            let response = self.interact(Id("item", index), line);
            if response.clicked() {
                chosen = Some(index);
            }
            if selected == Some(index) {
                self.fill(line, self.theme.selection);
            } else if response.hovered {
                self.fill(line, self.theme.hovered);
            }
            let ink = if response.hovered || selected == Some(index) {
                self.theme.strong
            } else {
                self.theme.control
            };
            self.write([line[0] + pad, line[1]], height, item, Font::Body, ink);
        }
        self.lower(clip);
        if chosen.is_some() || self.dismissed(popup, rect) {
            self.board.close();
        }
        chosen
    }

    pub(super) fn number(
        &mut self,
        id: Id,
        value: &mut f64,
        range: RangeInclusive<f64>,
        speed: f64,
        decimals: usize,
    ) -> bool {
        let text = shown(*value, decimals);
        let height = self.interact_height();
        let width = (self.measure(&text, Font::Body) + 2.0 * self.px(PAD)).max(self.px(NUMBER));
        if self.board.focus == Some(id)
            || self.board.leaving.contains(&id)
            || self.board.arriving == Some(id)
        {
            let mut typed = self.board.numbers.remove(&id).unwrap_or_default();
            if self.board.arriving == Some(id) {
                typed.clone_from(&text);
            }
            let rect = self.allocate([width, height]);
            let leave = self.edit(id, &mut typed, rect, Font::Body, "");
            if leave.is_none() {
                self.board.numbers.insert(id, typed);
            } else if leave == Some(Leave::Done)
                && let Ok(parsed) = typed.trim().parse::<f64>()
                && parsed.is_finite()
            {
                let parsed = rounded(parsed.clamp(*range.start(), *range.end()), decimals);
                let changed = parsed.to_bits() != value.to_bits();
                *value = parsed;
                return changed;
            }
            return false;
        }
        let rect = self.allocate([width, height]);
        let response = self.interact(id, rect);
        self.board.ordering.push(id);
        if response.pressed {
            self.board.drag = Some(Drag {
                id,
                origin: self.input.press.unwrap_or_default(),
                start: *value,
                moved: false,
            });
        }
        let mut changed = false;
        let mut moved = false;
        if let Some(drag) = &mut self.board.drag
            && drag.id == id
        {
            if let Some(pointer) = self.input.pointer {
                let delta = pointer[0] - drag.origin[0];
                drag.moved |= delta.abs() > SLOP * self.scale;
                if drag.moved {
                    let next = rounded(
                        (drag.start + f64::from(delta / self.scale) * speed)
                            .clamp(*range.start(), *range.end()),
                        decimals,
                    );
                    changed = next.to_bits() != value.to_bits();
                    *value = next;
                }
            }
            moved = drag.moved;
        }
        if response.hovered || moved {
            self.board.cursor = CursorIcon::EwResize;
        }
        if response.clicked() && !moved {
            self.board.take_focus(id);
            self.board.caret = Caret::all(&text);
            self.board.numbers.insert(id, text);
            self.board.scroll = 0.0;
            self.board.unsettled = true;
        }
        self.frame(rect, response);
        let ink = self.ink(response);
        let current = shown(*value, decimals);
        let inset = (rect[2] - self.measure(&current, Font::Body)) / 2.0;
        self.write(
            [rect[0] + inset, rect[1]],
            height,
            &current,
            Font::Body,
            ink,
        );
        changed
    }

    pub(super) fn field(
        &mut self,
        id: Id,
        text: &mut String,
        mono: bool,
        width: f32,
        hint: &str,
    ) -> bool {
        let rect = self.allocate([self.px(width), self.interact_height()]);
        let font = if mono { Font::Mono } else { Font::Body };
        self.edit(id, text, rect, font, hint).is_some()
    }

    fn caret_at(&mut self, text: &str, font: Font, x: f32) -> usize {
        let (family, size) = self.style(font);
        let mut left = 0.0;
        for (at, c) in text.char_indices() {
            let advance = self.form.advance(c, family, size);
            if x < left + advance / 2.0 {
                return at;
            }
            left += advance;
        }
        text.len()
    }

    fn handle(&mut self, id: Id, text: &mut String) -> Option<Leave> {
        let mut caret = self.board.caret.clamp(text);
        let mut leave = None;
        for event in &self.input.events {
            let composing = !self.board.preedit.is_empty();
            match event {
                Event::Text(typed) => {
                    let typed: String = typed.chars().filter(|&c| printable(c)).collect();
                    if !typed.is_empty() {
                        caret.replace(text, &typed);
                    }
                }
                Event::Paste(pasted) => caret.replace(text, &single(pasted)),
                Event::Preedit(preedit) => {
                    if !preedit.is_empty() && !caret.range().is_empty() {
                        caret.replace(text, "");
                    }
                    self.board.preedit.clone_from(preedit);
                }
                Event::Copy | Event::Cut if !caret.range().is_empty() => {
                    clipboard::write(text[caret.range()].to_owned());
                    if *event == Event::Cut {
                        caret.replace(text, "");
                    }
                }
                Event::Wait(_) | Event::Copy | Event::Cut => {}
                Event::SelectAll => caret = Caret::all(text),
                Event::Key { .. } if composing => {}
                Event::Key {
                    key,
                    shift,
                    word,
                    line,
                } => {
                    let target = |at: usize, forward: bool| match (forward, *line, *word) {
                        (false, true, _) => 0,
                        (true, true, _) => text.len(),
                        (false, false, true) => word_before(text, at),
                        (true, false, true) => word_after(text, at),
                        (false, false, false) => before(text, at),
                        (true, false, false) => after(text, at),
                    };
                    match key {
                        Key::Enter => leave = Some(Leave::Done),
                        Key::Escape => leave = Some(Leave::Cancel),
                        Key::Tab => {
                            leave = Some(Leave::Done);
                            let order = &self.board.order;
                            self.board.next =
                                order
                                    .iter()
                                    .position(|&other| other == id)
                                    .and_then(|index| {
                                        let next = if *shift {
                                            index.checked_sub(1).or(order.len().checked_sub(1))
                                        } else {
                                            Some((index + 1) % order.len())
                                        };
                                        next.and_then(|next| order.get(next)).copied()
                                    });
                        }
                        Key::Backspace | Key::Delete => {
                            if caret.range().is_empty() {
                                caret.anchor = target(caret.at, *key == Key::Delete);
                            }
                            caret.replace(text, "");
                        }
                        Key::Left | Key::Right => {
                            let forward = *key == Key::Right;
                            let range = caret.range();
                            caret.at = if !shift && !range.is_empty() && !line && !word {
                                if forward { range.end } else { range.start }
                            } else {
                                target(caret.at, forward)
                            };
                            if !shift {
                                caret.anchor = caret.at;
                            }
                        }
                        Key::Home | Key::End => {
                            caret.at = if *key == Key::End { text.len() } else { 0 };
                            if !shift {
                                caret.anchor = caret.at;
                            }
                        }
                    }
                }
            }
            if leave.is_some() {
                break;
            }
        }
        if !self.input.events.is_empty() {
            self.board.blink = Instant::now();
        }
        self.board.caret = caret;
        leave
    }

    fn edit(
        &mut self,
        id: Id,
        text: &mut String,
        rect: [f32; 4],
        font: Font,
        hint: &str,
    ) -> Option<Leave> {
        let response = self.interact(id, rect);
        if response.hovered {
            self.board.cursor = CursorIcon::Text;
        }
        self.board.ordering.push(id);
        let mut leave = None;
        if let Some(index) = self.board.leaving.iter().position(|&lost| lost == id) {
            self.board.leaving.remove(index);
            leave = Some(Leave::Done);
        }
        if self.board.arriving == Some(id) {
            self.board.arriving = None;
            self.board.take_focus(id);
            self.board.caret = Caret::all(text);
            self.board.scroll = 0.0;
        }
        let pad = self.px(PAD);
        let inner = [
            rect[0] + pad,
            rect[1],
            (rect[2] - 2.0 * pad).max(0.0),
            rect[3],
        ];
        if response.pressed
            && let Some(point) = self.input.press
        {
            if self.board.focus != Some(id) {
                self.board.take_focus(id);
                self.board.scroll = 0.0;
            }
            self.board.claimed = true;
            let at = self.caret_at(text, font, point[0] - inner[0] + self.board.scroll);
            self.board.caret = Caret { at, anchor: at };
            self.board.selecting = true;
        } else if self.board.focus == Some(id)
            && self.board.selecting
            && self.input.held
            && let Some(point) = self.input.pointer
        {
            self.board.caret.at =
                self.caret_at(text, font, point[0] - inner[0] + self.board.scroll);
        }
        let focused = self.board.focus == Some(id);
        if focused && leave.is_none() {
            leave = self.handle(id, text);
            if leave.is_some() {
                self.board.focus = None;
                self.board.preedit.clear();
            }
        }
        let focused = self.board.focus == Some(id);
        self.fill(rect, self.theme.field);
        let stroke = if focused {
            self.theme.focus
        } else if response.hovered {
            self.theme.hover_stroke
        } else {
            self.theme.stroke
        };
        self.outline(rect, stroke);
        let (family, size) = self.style(font);
        let caret = self.board.caret.clamp(text);
        let preedit = if focused {
            self.board.preedit.clone()
        } else {
            Preedit::default()
        };
        let shown = if preedit.is_empty() {
            text.clone()
        } else {
            let mut shown = text.clone();
            shown.insert_str(caret.at, preedit.text());
            shown
        };
        let offset = |form: &mut Form, at: usize| form.width(&shown[..at], family, size);
        let clause_x = offset(self.form, caret.at + preedit.clause().start);
        let caret_x = offset(self.form, caret.at + preedit.clause().end);
        if focused {
            if caret_x - self.board.scroll > inner[2] {
                self.board.scroll = caret_x - inner[2];
            }
            if clause_x < self.board.scroll {
                self.board.scroll = clause_x;
            }
        }
        let scroll = if focused { self.board.scroll } else { 0.0 };
        let clip = self.clip;
        self.set_clip(meet(clip, inner));
        let left = inner[0] - scroll;
        if focused && !caret.range().is_empty() {
            let range = caret.range();
            let start = offset(self.form, range.start);
            let end = offset(self.form, range.end);
            self.fill(
                [
                    left + start,
                    rect[1] + pad / 2.0,
                    end - start,
                    rect[3] - pad,
                ],
                self.theme.selection,
            );
        }
        if shown.is_empty() {
            self.write([left, rect[1]], rect[3], hint, font, self.theme.weak);
        } else {
            self.write([left, rect[1]], rect[3], &shown, font, self.theme.control);
        }
        let stroke = self.scale.round().max(1.0);
        if !preedit.is_empty() {
            let start = offset(self.form, caret.at);
            let end = offset(self.form, caret.at + preedit.text().len());
            let line = self.line(font);
            let underline = rect[1] + (rect[3] - line.height) / 2.0 + line.height - stroke;
            self.fill(
                [left + start, underline, end - start, stroke],
                self.theme.control,
            );
            self.fill(
                [
                    left + clause_x,
                    underline - stroke,
                    caret_x - clause_x,
                    stroke * 2.0,
                ],
                self.theme.control,
            );
        }
        if focused {
            let elapsed = self.board.blink.elapsed().as_millis() / BLINK.as_millis();
            if elapsed.is_multiple_of(2) {
                self.fill(
                    [
                        left + caret_x,
                        rect[1] + pad / 2.0,
                        stroke * 2.0,
                        rect[3] - pad,
                    ],
                    self.theme.focus,
                );
            }
            self.board.ime = Some([left + clause_x, rect[1], stroke * 2.0, rect[3]]);
        }
        self.set_clip(clip);
        leave
    }

    pub(super) fn color(&mut self, id: Id, color: &mut Rgb) -> bool {
        let rect = self.allocate(SWATCH.map(|points| self.px(points)));
        let response = self.interact(id, rect);
        if response.clicked() {
            if self.board.popup == Some(id) {
                self.board.close();
            } else {
                self.board.close();
                self.board.popup = Some(id);
                self.board.hsv = hsv(*color);
            }
        }
        self.fill(rect, *color);
        self.outline(
            rect,
            if response.hovered {
                self.theme.hover_stroke
            } else {
                self.theme.stroke
            },
        );
        if self.board.popup != Some(id) || !self.enabled {
            return false;
        }
        if rgb(self.board.hsv) != *color {
            self.board.hsv = hsv(*color);
        }
        let margin = self.px(MARGIN);
        let side = self.px(SQUARE).round();
        let strip = self.px(STRIP).round();
        let gap = self.px(GAP[0]);
        let popup = self.popup_rect(
            rect,
            [side + 2.0 * margin, side + gap + strip + 2.0 * margin],
        );
        let square = [
            (popup[0] + margin).round(),
            (popup[1] + margin).round(),
            side,
            side,
        ];
        let band = [square[0], square[1] + side + gap.round(), side, strip];
        let clip = self.raise(popup);
        let [width, height] = [side as u32, strip as u32];
        let hue = self.board.hsv[0];
        if self
            .board
            .shade
            .as_ref()
            .is_none_or(|(bits, length, _)| *bits != hue.to_bits() || *length != width)
        {
            let picture = paint(width, width, |x, y| {
                rgb([hue, fraction(x, width), 1.0 - fraction(y, width)])
            });
            self.board.shade = Some((hue.to_bits(), width, picture));
        }
        if self
            .board
            .hues
            .as_ref()
            .is_none_or(|(size, _)| *size != [width, height])
        {
            let picture = paint(width, height, |x, _| rgb([fraction(x, width), 1.0, 1.0]));
            self.board.hues = Some(([width, height], picture));
        }
        if let Some((_, _, picture)) = &self.board.shade {
            self.form
                .picture([square[0] as i32, square[1] as i32], picture);
        }
        if let Some((_, picture)) = &self.board.hues {
            self.form.picture([band[0] as i32, band[1] as i32], picture);
        }
        let mut changed = false;
        for (index, area) in [square, band].into_iter().enumerate() {
            let part = Id("picker", index);
            let response = self.interact(part, area);
            if response.pressed {
                self.board.drag = Some(Drag {
                    id: part,
                    origin: self.input.press.unwrap_or_default(),
                    start: 0.0,
                    moved: true,
                });
            }
            if self.board.drag.is_some_and(|drag| drag.id == part)
                && let Some(point) = self.input.pointer
            {
                let x = ((point[0] - area[0]) / area[2]).clamp(0.0, 1.0);
                let y = ((point[1] - area[1]) / area[3]).clamp(0.0, 1.0);
                if index == 0 {
                    self.board.hsv[1] = x;
                    self.board.hsv[2] = 1.0 - y;
                } else {
                    self.board.hsv[0] = x;
                }
                let next = rgb(self.board.hsv);
                changed |= next != *color;
                *color = next;
            }
        }
        let stroke = self.scale.round().max(1.0);
        let [_, saturation, value] = self.board.hsv;
        let marker = [
            square[0] + saturation * (side - 1.0) - 2.0 * stroke,
            square[1] + (1.0 - value) * (side - 1.0) - 2.0 * stroke,
            5.0 * stroke,
            5.0 * stroke,
        ];
        let contrast = if value > 0.5 { gray(0) } else { gray(255) };
        self.outline(marker, contrast);
        let notch = [
            band[0] + self.board.hsv[0] * (side - 1.0) - stroke,
            band[1],
            3.0 * stroke,
            strip,
        ];
        self.outline(notch, self.theme.strong);
        self.lower(clip);
        if self.board.drag.is_none_or(|drag| drag.id.0 != "picker") && self.dismissed(popup, rect) {
            self.board.close();
        }
        changed
    }

    pub(super) fn footer(&mut self, messages: &[(String, Rgb)]) -> f32 {
        if messages.is_empty() {
            return 0.0;
        }
        let margin = self.px(MARGIN);
        let (family, size) = self.style(Font::Body);
        let line = self.line(Font::Body);
        let width = self.size[0] - 2.0 * margin;
        let wrapped: Vec<_> = messages
            .iter()
            .map(|(text, color)| (text, *color, self.form.wrap(text, family, size, width)))
            .collect();
        let count: usize = wrapped.iter().map(|(_, _, lines)| lines.len()).sum();
        let height = line.height * count as f32 + 2.0 * margin;
        let top = self.size[1] - height;
        let stroke = self.scale.round().max(1.0);
        self.fill([0.0, top, self.size[0], stroke], self.theme.separator);
        let mut y = top + margin;
        for (text, color, lines) in wrapped {
            for range in lines {
                self.write([margin, y], line.height, &text[range], Font::Body, color);
                y += line.height;
            }
        }
        height
    }

    pub(super) fn scroll(&mut self, height: f32, draw: impl FnOnce(&mut Ui)) {
        let area = [0.0, 0.0, self.size[0], (self.size[1] - height).max(0.0)];
        let range = (self.board.content - area[3]).max(0.0);
        if self
            .input
            .pointer
            .is_some_and(|point| self.hit(area, point))
        {
            self.board.offset -= self.input.wheel;
        }
        let bar = self.px(BAR);
        let track = [
            area[0] + area[2] - bar,
            area[1] + self.px(2.0),
            bar - self.px(3.0),
            area[3] - self.px(4.0),
        ];
        if range > 0.0 {
            let thumb_height = (track[3] * area[3] / self.board.content)
                .max(self.px(THUMB))
                .min(track[3]);
            let travel = (track[3] - thumb_height).max(1.0);
            let id = Id("scrollbar", 0);
            let response = self.interact(id, track);
            if response.pressed {
                self.board.drag = Some(Drag {
                    id,
                    origin: self.input.press.unwrap_or_default(),
                    start: f64::from(self.board.offset.clamp(0.0, range)),
                    moved: true,
                });
            }
            if let Some(drag) = self.board.drag
                && drag.id == id
                && let Some(point) = self.input.pointer
            {
                self.board.offset =
                    drag.start as f32 + (point[1] - drag.origin[1]) * range / travel;
            }
            self.board.offset = self.board.offset.clamp(0.0, range);
            let thumb = [
                track[0],
                track[1] + travel * self.board.offset / range,
                track[2],
                thumb_height,
            ];
            let fill = if response.hovered || response.held() {
                self.theme.hover_stroke
            } else {
                self.theme.button
            };
            self.fill(thumb, fill);
        } else {
            self.board.offset = 0.0;
        }
        let margin = self.px(MARGIN);
        let top = area[1] + margin - self.board.offset;
        let outer = (self.region, self.clip);
        self.set_clip(meet(self.clip, [area[0], area[1], area[2] - bar, area[3]]));
        self.region = Region::new(
            area[0] + margin,
            area[0] + area[2] - bar - margin,
            top,
            false,
        );
        draw(self);
        self.board.content = self.region.bottom + margin - (area[1] - self.board.offset);
        self.region = outer.0;
        self.set_clip(outer.1);
    }
}

#[cfg(test)]
mod tests {
    use winit::event::ElementState;

    use super::{Event, Input, Key};

    fn text(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    fn press(key: Key) -> Event {
        Event::Key {
            key,
            shift: false,
            word: false,
            line: false,
        }
    }

    fn input(events: Vec<Event>) -> Input {
        Input {
            events,
            ..Input::default()
        }
    }

    #[test]
    fn batch_hands_out_every_event_while_no_paste_waits() {
        let mut input = input(vec![text("a"), text("b")]);
        assert_eq!(input.batch().events, [text("a"), text("b")]);
        assert!(!input.ready());
    }

    #[test]
    fn batch_stops_before_a_paste_that_waits() {
        let mut input = input(vec![text("a"), Event::Wait(1), text("b")]);
        assert!(input.ready());
        assert_eq!(input.batch().events, [text("a")]);
        assert!(!input.ready());
        assert_eq!(input.batch().events, []);
    }

    #[test]
    fn paste_comes_before_the_keys_typed_after_it() {
        let mut input = input(vec![Event::Wait(1), text("b")]);
        input.fill(1, Some("a".to_owned()));
        assert!(input.ready());
        assert_eq!(
            input.batch().events,
            [Event::Paste("a".to_owned()), text("b")]
        );
    }

    #[test]
    fn clipboard_without_text_releases_the_keys_typed_after_the_paste() {
        let mut input = input(vec![Event::Wait(1), text("b")]);
        input.fill(1, None);
        assert_eq!(input.batch().events, [text("b")]);
    }

    #[test]
    fn first_paste_leaves_the_second_waiting() {
        let mut input = input(vec![Event::Wait(1), Event::Wait(2), text("b")]);
        input.fill(1, Some("a".to_owned()));
        assert_eq!(input.batch().events, [Event::Paste("a".to_owned())]);
        assert!(input.waits(2));
        assert!(!input.waits(1));
    }

    #[test]
    fn batch_ends_with_the_key_that_leaves_a_field() {
        for key in [Key::Enter, Key::Escape, Key::Tab] {
            let mut input = input(vec![text("a"), press(key), text("b")]);
            assert_eq!(input.batch().events, [text("a"), press(key)]);
            assert!(input.ready());
            assert_eq!(input.batch().events, [text("b")]);
        }
    }

    #[test]
    fn batch_hands_out_a_press_and_a_release_once() {
        let mut input = Input::default();
        input.point(Some([1.0, 2.0]));
        input.button(ElementState::Pressed);
        input.button(ElementState::Released);
        let batch = input.batch();
        assert_eq!(batch.press, Some([1.0, 2.0]));
        assert!(batch.release);
        let batch = input.batch();
        assert_eq!(batch.press, None);
        assert!(!batch.release);
        assert_eq!(batch.pointer, Some([1.0, 2.0]));
    }

    #[test]
    fn press_drops_a_paste_that_waits_and_the_keys_after_it() {
        let mut input = input(vec![text("a"), Event::Wait(1), text("b")]);
        input.button(ElementState::Pressed);
        assert!(!input.waits(1));
        assert_eq!(input.batch().events, [text("a")]);
    }
}
