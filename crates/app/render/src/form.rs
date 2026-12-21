use std::collections::HashMap;
use std::error::Error;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use dartel_font::{Line, Typeface, Typesetter};
use dartel_term::Picture;
use winit::window::Window;

use crate::atlas::Atlas;
use crate::gpu::{ATLAS_SIZE, Gpu, Graphics, Layer, Quad, append};

#[derive(Clone, Copy)]
struct Glyph {
    origin: [u16; 2],
    size: [u16; 2],
    left: i16,
    top: i16,
    colored: bool,
}

#[derive(Default)]
struct List {
    quads: Vec<Quad>,
    layers: Vec<Layer>,
}

fn same(layer: Option<&Arc<Picture>>, picture: Option<&Arc<Picture>>) -> bool {
    match (layer, picture) {
        (None, None) => true,
        (Some(layer), Some(picture)) => Arc::ptr_eq(layer, picture),
        _ => false,
    }
}

impl List {
    fn push(&mut self, quad: Quad, picture: Option<&Arc<Picture>>) {
        match self.layers.last_mut() {
            Some(layer) if same(layer.picture.as_ref(), picture) => layer.count += 1,
            _ => self.layers.push(Layer {
                picture: picture.cloned(),
                count: 1,
            }),
        }
        self.quads.push(quad);
    }

    fn clear(&mut self) {
        self.quads.clear();
        self.layers.clear();
    }
}

fn clipped(quad: Quad, clip: Option<[i32; 4]>) -> Option<Quad> {
    let [x, y, width, height] = quad.rect.map(i32::from);
    let [left, top, right, bottom] = clip.map_or([x, y, x + width, y + height], |clip| {
        [
            x.max(clip[0]),
            y.max(clip[1]),
            (x + width).min(clip[0] + clip[2]),
            (y + height).min(clip[1] + clip[3]),
        ]
    });
    if right <= left || bottom <= top {
        return None;
    }
    let source = if quad.source[2] == 0 {
        quad.source
    } else {
        [
            quad.source[0] + (left - x) as u16,
            quad.source[1] + (top - y) as u16,
            (right - left) as u16,
            (bottom - top) as u16,
        ]
    };
    Some(Quad {
        rect: [
            left as i16,
            top as i16,
            (right - left) as i16,
            (bottom - top) as i16,
        ],
        source,
        color: quad.color,
    })
}

fn wide(c: char) -> bool {
    dartel_width::width(c) == Some(2)
}

fn opening(c: char) -> bool {
    matches!(
        c,
        '(' | '['
            | '{'
            | '\u{3008}'
            | '\u{300A}'
            | '\u{300C}'
            | '\u{300E}'
            | '\u{3010}'
            | '\u{3014}'
            | '\u{FF08}'
    )
}

fn closing(c: char) -> bool {
    matches!(
        c,
        ')' | ']'
            | '}'
            | ','
            | '.'
            | '\u{3001}'
            | '\u{3002}'
            | '\u{3009}'
            | '\u{300B}'
            | '\u{300D}'
            | '\u{300F}'
            | '\u{3011}'
            | '\u{3015}'
            | '\u{30FC}'
            | '\u{FF01}'
            | '\u{FF09}'
            | '\u{FF0C}'
            | '\u{FF0E}'
            | '\u{FF1F}'
    )
}

fn breakable(previous: char, next: char) -> bool {
    if closing(next) || opening(previous) {
        return false;
    }
    previous == ' ' || ((wide(previous) || wide(next)) && next != ' ')
}

fn wrap(text: &str, width: f32, mut advance: impl FnMut(char) -> f32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut offset = 0;
    for paragraph in text.split('\n') {
        let mut start = 0;
        let mut split = None;
        let mut x = 0.0;
        let mut previous = None;
        for (at, c) in paragraph.char_indices() {
            if previous.is_some_and(|previous| breakable(previous, c)) {
                split = Some(at);
            }
            previous = Some(c);
            let step = advance(c);
            if at > start && c != ' ' && x + step > width {
                let end = split.filter(|&end| end > start).unwrap_or(at);
                lines.push(offset + start..offset + start + paragraph[start..end].trim_end().len());
                start = at - paragraph[end..at].trim_start_matches(' ').len();
                x = paragraph[start..at].chars().map(&mut advance).sum();
                split = None;
            }
            x += step;
        }
        lines.push(offset + start..offset + start + paragraph[start..].trim_end().len());
        offset += paragraph.len() + 1;
    }
    lines
}

pub struct Form {
    gpu: Gpu,
    typesetter: Typesetter,
    atlas: Atlas,
    generation: u64,
    glyphs: HashMap<(char, usize, u32), Option<Glyph>>,
    advances: HashMap<(char, usize, u32), f32>,
    lists: [List; 2],
    bytes: Vec<u8>,
    above: bool,
    clip: Option<[i32; 4]>,
    full: bool,
}

impl Form {
    pub fn new(
        window: Arc<Window>,
        graphics: &Rc<Graphics>,
        faces: [Vec<Typeface>; 2],
    ) -> Result<Form, Box<dyn Error>> {
        let gpu = Gpu::new(window, Some(graphics))?;
        let atlas = gpu.graphics().atlas();
        Ok(Form {
            gpu,
            typesetter: Typesetter::new(faces),
            generation: atlas.generation(),
            atlas,
            glyphs: HashMap::new(),
            advances: HashMap::new(),
            lists: Default::default(),
            bytes: Vec::new(),
            above: false,
            clip: None,
            full: false,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.gpu.resize(width, height);
    }

    #[must_use]
    pub fn line(&self, family: usize, size: f32) -> Line {
        self.typesetter.line(family, size)
    }

    pub fn advance(&mut self, c: char, family: usize, size: f32) -> f32 {
        let key = (c, family, size.to_bits());
        if let Some(&advance) = self.advances.get(&key) {
            return advance;
        }
        let advance = self.typesetter.advance(c, family, size);
        self.advances.insert(key, advance);
        advance
    }

    pub fn width(&mut self, text: &str, family: usize, size: f32) -> f32 {
        text.chars().map(|c| self.advance(c, family, size)).sum()
    }

    pub fn wrap(&mut self, text: &str, family: usize, size: f32, width: f32) -> Vec<Range<usize>> {
        wrap(text, width, |c| self.advance(c, family, size))
    }

    pub fn clip(&mut self, clip: Option<[i32; 4]>) {
        self.clip = clip;
    }

    pub fn raise(&mut self, above: bool) {
        self.above = above;
    }

    fn push(&mut self, quad: Quad, picture: Option<&Arc<Picture>>) {
        if let Some(quad) = clipped(quad, self.clip) {
            self.lists[usize::from(self.above)].push(quad, picture);
        }
    }

    pub fn fill(&mut self, rect: [i32; 4], color: [u8; 4]) {
        self.push(
            Quad {
                rect: rect.map(|value| value as i16),
                source: [0; 4],
                color,
            },
            None,
        );
    }

    pub fn picture(&mut self, origin: [i32; 2], picture: &Arc<Picture>) {
        self.push(
            Quad {
                rect: [
                    origin[0] as i16,
                    origin[1] as i16,
                    picture.width as i16,
                    picture.height as i16,
                ],
                source: [0, 0, picture.width as u16, picture.height as u16],
                color: [u8::MAX; 4],
            },
            Some(picture),
        );
    }

    fn glyph(&mut self, c: char, family: usize, size: f32) -> Option<Glyph> {
        let generation = self.atlas.generation();
        if generation != self.generation {
            self.glyphs.clear();
            self.generation = generation;
        }
        let key = (c, family, size.to_bits());
        if let Some(&glyph) = self.glyphs.get(&key) {
            return glyph;
        }
        let raster = self.typesetter.rasterize(c, family, size).filter(|raster| {
            (1..=ATLAS_SIZE).contains(&raster.width) && (1..=ATLAS_SIZE).contains(&raster.height)
        });
        let glyph = match raster {
            Some(raster) => {
                let size = [raster.width, raster.height];
                let Some(origin) = self.atlas.place(size, raster.pixels, raster.colored) else {
                    self.atlas.clear();
                    self.glyphs.clear();
                    self.generation = self.atlas.generation();
                    self.full = true;
                    return None;
                };
                Some(Glyph {
                    origin,
                    size: size.map(|side| side as u16),
                    left: raster.left as i16,
                    top: raster.top as i16,
                    colored: raster.colored,
                })
            }
            None => None,
        };
        self.glyphs.insert(key, glyph);
        glyph
    }

    pub fn text(
        &mut self,
        origin: [f32; 2],
        text: &str,
        family: usize,
        size: f32,
        color: [u8; 4],
    ) -> f32 {
        let baseline = origin[1].round() as i32;
        text.chars().fold(origin[0], |x, c| {
            if let Some(glyph) = self.glyph(c, family, size) {
                self.push(
                    Quad {
                        rect: [
                            (x.round() as i32 + i32::from(glyph.left)) as i16,
                            (baseline - i32::from(glyph.top)) as i16,
                            glyph.size[0] as i16,
                            glyph.size[1] as i16,
                        ],
                        source: [
                            glyph.origin[0],
                            glyph.origin[1],
                            glyph.size[0],
                            glyph.size[1],
                        ],
                        color: if glyph.colored { [u8::MAX; 4] } else { color },
                    },
                    None,
                );
            }
            x + self.advance(c, family, size)
        })
    }

    pub fn discard(&mut self) {
        for list in &mut self.lists {
            list.clear();
        }
    }

    pub fn present(&mut self, clear: [u8; 3]) -> bool {
        self.atlas.flush(&self.gpu);
        let [below, above] = &mut self.lists;
        below.quads.append(&mut above.quads);
        below.layers.append(&mut above.layers);
        self.bytes.clear();
        append(&below.quads, 0, &mut self.bytes);
        let drawn = self.gpu.draw(
            &self.bytes,
            std::slice::from_ref(&(0..self.bytes.len())),
            &below.layers,
            clear.map(|channel| f64::from(channel) / 255.0),
        );
        self.discard();
        drawn && !std::mem::take(&mut self.full)
    }
}

#[cfg(test)]
mod tests {
    use super::wrap;

    fn lines(text: &str, width: f32) -> Vec<&str> {
        wrap(text, width, |c| {
            if dartel_width::width(c) == Some(2) {
                2.0
            } else {
                1.0
            }
        })
        .into_iter()
        .map(|range| &text[range])
        .collect()
    }

    #[test]
    fn short_text_stays_on_one_line() {
        assert_eq!(lines("one two", 10.0), ["one two"]);
    }

    #[test]
    fn latin_text_breaks_at_the_last_space_that_fits() {
        assert_eq!(lines("one two three", 9.0), ["one two", "three"]);
    }

    #[test]
    fn word_longer_than_the_line_breaks_between_characters() {
        assert_eq!(lines("abcdefgh", 3.0), ["abc", "def", "gh"]);
    }

    #[test]
    fn wide_text_breaks_between_any_two_characters() {
        assert_eq!(
            lines("\u{65e5}\u{672c}\u{8a9e}\u{306e}\u{6587}", 4.0),
            ["\u{65e5}\u{672c}", "\u{8a9e}\u{306e}", "\u{6587}"]
        );
    }

    #[test]
    fn closing_punctuation_stays_with_the_character_before_it() {
        assert_eq!(
            lines("\u{65e5}\u{672c}\u{3002}\u{8a9e}", 4.0),
            ["\u{65e5}", "\u{672c}\u{3002}", "\u{8a9e}"]
        );
    }

    #[test]
    fn newline_starts_a_new_line() {
        assert_eq!(lines("one\ntwo", 10.0), ["one", "two"]);
    }
}
