use super::cluster::{Cluster, Parser, Token};
use super::face::{Tables, Tag};
use super::glyphs::Buffer;
use super::gsub::{self, Gdef, Store};
use super::{Chosen, Face, Fonts, Ligature, REGULAR, morx};

const SHAPES: usize = 4096;

pub(super) enum Substitution {
    Nothing,
    Gsub(Store),
    Morx(u32),
}

impl Substitution {
    fn read(data: &[u8], tables: &Tables, chosen: &[Chosen]) -> Substitution {
        let gsub = tables.offset(Tag::Gsub);
        if gsub != 0 {
            let gdef = Gdef::read(data, tables.offset(Tag::Gdef));
            return Store::build(data, &gdef, gsub, chosen)
                .map_or(Substitution::Nothing, Substitution::Gsub);
        }
        match tables.offset(Tag::Morx) {
            0 => Substitution::Nothing,
            morx => Substitution::Morx(morx),
        }
    }
}

fn ligates(data: &[u8], tables: &Tables, chosen: &[Chosen]) -> bool {
    let gsub = tables.offset(Tag::Gsub);
    let gpos = tables.offset(Tag::Gpos);
    if gsub != 0 || gpos != 0 {
        return gsub::ligates(data, gsub, gpos, chosen);
    }
    match tables.offset(Tag::Morx) {
        0 => false,
        offset => morx::ligates(data, offset),
    }
}

impl Face {
    fn vary(&self, glyph: u16) -> u16 {
        match &self.substitution {
            Some(Substitution::Gsub(store)) => store.vary(self.bytes(), glyph),
            _ => glyph,
        }
    }
}

pub(super) struct Shaper {
    cluster: Cluster,
    buffer: Buffer,
}

impl Shaper {
    pub(super) fn new() -> Shaper {
        Shaper {
            cluster: Cluster::new(),
            buffer: Buffer::default(),
        }
    }

    fn run(
        &mut self,
        face: &Face,
        tokens: impl Iterator<Item = Token>,
        f: impl FnMut((u32, u32), &[u16]),
    ) {
        self.buffer.clear();
        let mut parser = Parser::new(tokens);
        while parser.next(&mut self.cluster) {
            self.cluster.map(|c| face.glyph(c));
            self.buffer.push(
                self.cluster.mapped(),
                (self.cluster.start, self.cluster.end),
            );
        }
        if !self.buffer.glyphs.is_empty() {
            let data = face.bytes();
            match &face.substitution {
                Some(Substitution::Gsub(store)) => {
                    let gdef = Gdef::read(data, face.tables.offset(Tag::Gdef));
                    gdef.classify(&mut self.buffer);
                    store.apply(data, &gdef, &mut self.buffer);
                    self.buffer.settle(false);
                }
                Some(Substitution::Morx(offset)) => {
                    morx::apply(data, *offset, &mut self.buffer);
                    self.buffer.settle(true);
                }
                Some(Substitution::Nothing) | None => self.buffer.settle(false),
            }
        }
        self.buffer.clusters(f);
    }
}

impl Fonts {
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

    fn prepare(&mut self, index: usize) {
        let face = &mut self.faces[index];
        if face.substitution.is_none() {
            let chosen = if self.styles.contains(&index) {
                &self.features[..]
            } else {
                &[]
            };
            face.substitution = Some(Substitution::read(face.bytes(), &face.tables, chosen));
        }
    }

    pub(super) fn ligates(&mut self) -> bool {
        let index = self.styles[REGULAR];
        if !self.features.is_empty() {
            self.prepare(index);
        }
        let face = &self.faces[index];
        matches!(&face.substitution, Some(Substitution::Gsub(store)) if store.joins())
            || ligates(face.bytes(), &face.tables, &self.features)
    }

    pub(super) fn vary(&mut self, index: usize, glyph: u16) -> u16 {
        if self.features.is_empty() {
            return glyph;
        }
        self.prepare(index);
        self.faces[index].vary(glyph)
    }

    fn substitute(&mut self, text: &str, style: usize) -> Box<[Ligature]> {
        let index = self.styles[style];
        self.prepare(index);
        let face = &self.faces[index];
        let nominal: Vec<u16> = text.chars().map(|c| face.vary(face.glyph(c))).collect();
        let tokens = text
            .chars()
            .zip(0..)
            .map(|(ch, offset)| Token { ch, offset, len: 1 });
        let mut found = Vec::new();
        self.shaper.run(face, tokens, |(start, end), glyphs| {
            let start = start as usize;
            let cells = (end as usize).saturating_sub(start);
            if let Some(&glyph) = glyphs.first()
                && (cells > 1 || nominal.get(start) != Some(&glyph))
            {
                found.push(Ligature {
                    start,
                    cells,
                    glyph,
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

    fn merge(&mut self, text: &str, style: usize) -> Option<(usize, u16)> {
        let first = text.chars().next()?;
        let index = self
            .colorful(first)
            .or_else(|| self.drawing(first, style))?;
        self.prepare(index);
        let tokens = text.char_indices().map(|(offset, ch)| Token {
            ch,
            offset: offset as u32,
            len: ch.len_utf8() as u32,
        });
        let mut count = 0;
        let mut last = 0;
        self.shaper.run(&self.faces[index], tokens, |_, glyphs| {
            count += glyphs.len();
            if let Some(&glyph) = glyphs.last() {
                last = glyph;
            }
        });
        (count == 1 && last != 0).then_some((index, last))
    }
}
