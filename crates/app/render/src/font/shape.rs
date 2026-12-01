use swash::text::cluster::{CharCluster, Parser, Token};
use swash::text::{Codepoint, Script};
use swash::{FontRef, Tag, tag_from_bytes};

use super::{Fonts, Ligature};

const SCRIPTS: [Tag; 2] = [tag_from_bytes(b"DFLT"), tag_from_bytes(b"latn")];
const LIGATING: [Tag; 3] = [
    tag_from_bytes(b"calt"),
    tag_from_bytes(b"liga"),
    tag_from_bytes(b"clig"),
];
const SHAPES: usize = 4096;

pub(super) fn ligates(font: FontRef<'_>) -> bool {
    font.writing_systems()
        .filter(|system| SCRIPTS.contains(&system.script_tag()))
        .flat_map(|system| system.features())
        .any(|feature| LIGATING.contains(&feature.tag()))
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
}
