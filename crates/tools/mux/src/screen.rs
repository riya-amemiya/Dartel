use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::sync::Arc;

use dartel_term::{Attrs, Color, CursorShape, Modes, Style, Term};

use crate::layout::Rect;

pub const SPACER: char = '\0';

const GONE: u16 = u16::MAX;
const DRAGS: &[u8] = b"\x1b[?1003l\x1b[?1002h\x1b[?1006h";
const MOTION: &[u8] = b"\x1b[?1003h\x1b[?1006h";

const ATTRS: [(Attrs, &str); 12] = [
    (Attrs::BOLD, "1"),
    (Attrs::DIM, "2"),
    (Attrs::ITALIC, "3"),
    (Attrs::UNDERLINE, "4"),
    (Attrs::DOUBLE_UNDERLINE, "4:2"),
    (Attrs::CURLY_UNDERLINE, "4:3"),
    (Attrs::DOTTED_UNDERLINE, "4:4"),
    (Attrs::DASHED_UNDERLINE, "4:5"),
    (Attrs::BLINK, "5"),
    (Attrs::INVERSE, "7"),
    (Attrs::HIDDEN, "8"),
    (Attrs::STRIKETHROUGH, "9"),
];

const FORWARDED: [(Modes, &[u8], &[u8]); 4] = [
    (Modes::APP_CURSOR, b"\x1b[?1h", b"\x1b[?1l"),
    (Modes::APP_KEYPAD, b"\x1b=", b"\x1b>"),
    (Modes::BRACKETED_PASTE, b"\x1b[?2004h", b"\x1b[?2004l"),
    (Modes::FOCUS, b"\x1b[?1004h", b"\x1b[?1004l"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub ch: char,
    pub wide: bool,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    pub marks: Vec<(u16, char)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub line: u16,
    pub column: u16,
    pub shape: CursorShape,
    pub blinking: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Links {
    uris: Vec<Arc<str>>,
    ids: HashMap<Arc<str>, u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub cols: u16,
    pub lines: Vec<Line>,
    pub links: Links,
    pub cursor: Option<Cursor>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outer {
    pub modes: [bool; 4],
    pub motion: bool,
    pub keyboard: u8,
}

#[derive(Debug, Default)]
pub struct Painter {
    shown: Option<Frame>,
    outer: Option<Outer>,
    shape: Option<u8>,
}

impl Default for Glyph {
    fn default() -> Glyph {
        Glyph {
            ch: ' ',
            wide: false,
            style: Style::default(),
        }
    }
}

impl Outer {
    #[must_use]
    pub fn of(term: &Term) -> Outer {
        Outer {
            modes: FORWARDED.map(|(mode, _, _)| term.modes().contains(mode)),
            motion: term.modes().contains(Modes::MOUSE_MOTION),
            keyboard: term.keyboard(),
        }
    }
}

impl Links {
    pub fn id(&mut self, uri: &str) -> u16 {
        if let Some(&id) = self.ids.get(uri) {
            return id;
        }
        if uri.is_empty()
            || uri.chars().any(char::is_control)
            || self.uris.len() + 1 >= usize::from(GONE)
        {
            return 0;
        }
        let uri: Arc<str> = Arc::from(uri);
        self.uris.push(Arc::clone(&uri));
        let id = self.uris.len() as u16;
        self.ids.insert(uri, id);
        id
    }

    #[must_use]
    pub fn uri(&self, id: u16) -> Option<&str> {
        id.checked_sub(1)
            .and_then(|index| self.uris.get(usize::from(index)))
            .map(|uri| &**uri)
    }
}

impl Frame {
    #[must_use]
    pub fn new(cols: u16, lines: u16) -> Frame {
        Frame {
            cols,
            lines: vec![
                Line {
                    glyphs: vec![Glyph::default(); usize::from(cols)],
                    marks: Vec::new(),
                };
                usize::from(lines)
            ],
            links: Links::default(),
            cursor: None,
        }
    }

    fn relink(&mut self, links: &Links) {
        if self.links.uris == links.uris {
            return;
        }
        let ids: Vec<u16> = self
            .links
            .uris
            .iter()
            .map(|uri| links.ids.get(uri).copied().unwrap_or(GONE))
            .collect();
        for glyph in self.lines.iter_mut().flat_map(|line| &mut line.glyphs) {
            let index = usize::from(glyph.style.link);
            if index > 0 {
                glyph.style.link = ids.get(index - 1).copied().unwrap_or(GONE);
            }
        }
    }

    pub fn put(&mut self, line: u16, column: u16, glyph: Glyph) {
        if let Some(target) = self
            .lines
            .get_mut(usize::from(line))
            .and_then(|line| line.glyphs.get_mut(usize::from(column)))
        {
            *target = glyph;
        }
    }

    pub fn fill(&mut self, area: Rect, glyph: Glyph) {
        for line in area.y..area.y.saturating_add(area.lines) {
            for column in area.x..area.x.saturating_add(area.cols) {
                self.put(line, column, glyph);
            }
        }
    }

    pub fn pane(&mut self, area: Rect, term: &Term) {
        let cols = usize::from(area.cols);
        let start = usize::from(area.x);
        let mut links = HashMap::new();
        for line in 0..usize::from(area.lines).min(term.lines()) {
            let row = term.visible_row(line);
            let Some(target) = self.lines.get_mut(usize::from(area.y) + line) else {
                break;
            };
            for (column, cell) in row.cells().iter().take(cols).enumerate() {
                let Some(glyph) = target.glyphs.get_mut(start + column) else {
                    break;
                };
                let own = term.style(cell.style());
                let style = Style {
                    link: if own.link == 0 {
                        0
                    } else {
                        *links.entry(own.link).or_insert_with(|| {
                            term.link(own.link).map_or(0, |uri| self.links.id(uri))
                        })
                    },
                    ..own
                };
                *glyph = if cell.is_spacer() {
                    Glyph {
                        ch: SPACER,
                        wide: false,
                        style,
                    }
                } else if cell.is_wide() && column + 1 >= cols {
                    Glyph {
                        ch: ' ',
                        wide: false,
                        style,
                    }
                } else {
                    Glyph {
                        ch: cell.ch().filter(|c| !c.is_control()).unwrap_or(' '),
                        wide: cell.is_wide(),
                        style,
                    }
                };
                if glyph.ch != ' ' {
                    target.marks.extend(
                        row.marks(column)
                            .map(|mark| ((start + column) as u16, mark)),
                    );
                }
            }
        }
    }

    pub fn text(&mut self, line: u16, column: u16, text: &str, style: Style, end: u16) -> u16 {
        let mut at = column;
        for c in text.chars() {
            match dartel_width::width(c) {
                Some(0) => {}
                Some(2) if at.saturating_add(2) <= end => {
                    self.put(
                        line,
                        at,
                        Glyph {
                            ch: c,
                            wide: true,
                            style,
                        },
                    );
                    self.put(
                        line,
                        at + 1,
                        Glyph {
                            ch: SPACER,
                            wide: false,
                            style,
                        },
                    );
                    at += 2;
                }
                width if at < end && width != Some(2) => {
                    self.put(
                        line,
                        at,
                        Glyph {
                            ch: if width.is_some() { c } else { ' ' },
                            wide: false,
                            style,
                        },
                    );
                    at += 1;
                }
                _ => break,
            }
        }
        at
    }
}

fn color(out: &mut Vec<u8>, code: u8, color: Color) {
    let bits = color.bits();
    let _ = if color == Color::DEFAULT {
        Ok(())
    } else if color == Color::indexed(bits as u8) {
        write!(out, ";{code};5;{}", bits as u8)
    } else {
        write!(
            out,
            ";{code};2;{};{};{}",
            (bits >> 16) as u8,
            (bits >> 8) as u8,
            bits as u8
        )
    };
}

fn sgr(out: &mut Vec<u8>, pen: &mut Option<Style>, style: Style) {
    if *pen == Some(style) {
        return;
    }
    out.extend_from_slice(b"\x1b[0");
    for (attr, code) in ATTRS {
        if style.attrs.contains(attr) {
            let _ = write!(out, ";{code}");
        }
    }
    color(out, 38, style.foreground);
    color(out, 48, style.background);
    color(out, 58, style.underline);
    out.push(b'm');
    *pen = Some(style);
}

fn shape(cursor: Cursor) -> u8 {
    let base = match cursor.shape {
        CursorShape::Block if !cursor.blinking => return 0,
        CursorShape::Block => 1,
        CursorShape::Underline => 3,
        CursorShape::Bar => 5,
    };
    base + u8::from(!cursor.blinking)
}

fn span(line: &[Glyph], old: &[Glyph]) -> (usize, usize) {
    let differs = |column: &usize| line.get(*column) != old.get(*column);
    let from = (0..line.len()).find(differs).unwrap_or(line.len());
    let to = (0..line.len())
        .rev()
        .find(differs)
        .map_or(from, |last| last + 1);
    let spacer = |glyphs: &[Glyph], column: usize| {
        glyphs.get(column).is_some_and(|glyph| glyph.ch == SPACER)
    };
    let wide = |glyphs: &[Glyph], column: usize| glyphs.get(column).is_some_and(|glyph| glyph.wide);
    let from = if spacer(line, from) || spacer(old, from) {
        from.saturating_sub(1)
    } else {
        from
    };
    let to = if to > 0 && (wide(line, to - 1) || wide(old, to - 1)) {
        (to + 1).min(line.len())
    } else {
        to
    };
    (from, to)
}

struct Brush<'a> {
    out: Vec<u8>,
    pen: Option<Style>,
    at: Option<(usize, usize)>,
    links: &'a Links,
    link: u16,
}

impl Brush<'_> {
    fn point(&mut self, link: u16) {
        if self.link == link {
            return;
        }
        self.link = link;
        if let Some(uri) = self.links.uri(link) {
            let mut hasher = DefaultHasher::new();
            uri.hash(&mut hasher);
            let _ = write!(self.out, "\x1b]8;id={:x};{uri}\x1b\\", hasher.finish());
        } else {
            self.out.extend_from_slice(b"\x1b]8;;\x1b\\");
        }
    }

    fn dress(&mut self, style: Style) {
        self.point(style.link);
        sgr(&mut self.out, &mut self.pen, Style { link: 0, ..style });
    }

    fn go(&mut self, line: usize, column: usize) {
        if self.at != Some((line, column)) {
            let _ = write!(self.out, "\x1b[{};{}H", line + 1, column + 1);
            self.at = Some((line, column));
        }
    }

    fn row(&mut self, index: usize, line: &Line, from: usize, to: usize) {
        let blank = Glyph::default();
        if line.glyphs[from..].iter().all(|glyph| *glyph == blank)
            && line
                .marks
                .iter()
                .all(|(column, _)| usize::from(*column) < from)
        {
            self.go(index, from);
            self.dress(blank.style);
            self.out.extend_from_slice(b"\x1b[K");
            return;
        }
        for (column, glyph) in line.glyphs.iter().enumerate().take(to).skip(from) {
            if glyph.ch == SPACER {
                continue;
            }
            self.go(index, column);
            self.dress(glyph.style);
            let mut buffer = [0; 4];
            self.out
                .extend_from_slice(glyph.ch.encode_utf8(&mut buffer).as_bytes());
            for (_, mark) in line
                .marks
                .iter()
                .filter(|(at, _)| usize::from(*at) == column)
            {
                self.out
                    .extend_from_slice(mark.encode_utf8(&mut buffer).as_bytes());
            }
            self.at = glyph
                .ch
                .is_ascii()
                .then_some((index, column + 1))
                .filter(|_| line.marks.is_empty());
        }
    }
}

impl Painter {
    pub fn invalidate(&mut self) {
        *self = Painter::default();
    }

    pub fn draw(&mut self, frame: Frame, outer: Outer) -> Vec<u8> {
        let mut brush = Brush {
            out: b"\x1b[?2026h\x1b[?25l".to_vec(),
            pen: None,
            at: None,
            links: &frame.links,
            link: 0,
        };
        let shown = match self.shown.take() {
            Some(mut shown)
                if shown.cols == frame.cols && shown.lines.len() == frame.lines.len() =>
            {
                shown.relink(&frame.links);
                shown
            }
            _ => {
                brush.out.extend_from_slice(b"\x1b[0m\x1b[H\x1b[2J");
                brush.pen = Some(Style::default());
                Frame::new(frame.cols, frame.lines.len() as u16)
            }
        };
        for (index, (line, old)) in frame.lines.iter().zip(&shown.lines).enumerate() {
            if line == old {
                continue;
            }
            let (from, to) = if line.marks == old.marks {
                span(&line.glyphs, &old.glyphs)
            } else {
                (0, line.glyphs.len())
            };
            if from < to {
                brush.row(index, line, from, to);
            }
        }
        brush.point(0);
        let mut out = brush.out;
        for (index, (_, on, off)) in FORWARDED.iter().enumerate() {
            if self
                .outer
                .is_none_or(|shown| shown.modes[index] != outer.modes[index])
            {
                out.extend_from_slice(if outer.modes[index] { on } else { off });
            }
        }
        if self.outer.is_none_or(|shown| shown.motion != outer.motion) {
            out.extend_from_slice(if outer.motion { MOTION } else { DRAGS });
        }
        if self
            .outer
            .is_none_or(|shown| shown.keyboard != outer.keyboard)
        {
            let _ = write!(out, "\x1b[={};1u", outer.keyboard);
        }
        self.outer = Some(outer);
        if let Some(cursor) = frame.cursor {
            let code = shape(cursor);
            if self.shape != Some(code) {
                let _ = write!(out, "\x1b[{code} q");
                self.shape = Some(code);
            }
            let _ = write!(
                out,
                "\x1b[{};{}H\x1b[?25h",
                cursor.line + 1,
                cursor.column + 1
            );
        }
        out.extend_from_slice(b"\x1b[?2026l");
        self.shown = Some(frame);
        out
    }
}
