use std::ops::Range;

use super::{be, glyf, variation};

#[derive(Clone, Copy, Default)]
pub(crate) struct Span {
    start: u32,
    end: u32,
}

impl Span {
    fn range(self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Tag {
    Head,
    Hhea,
    Hmtx,
    Maxp,
    Os2,
    Post,
    Cmap,
    Glyf,
    Loca,
    Cff,
    Cff2,
    Colr,
    Cpal,
    Sbix,
    Cbdt,
    Cblc,
    Name,
    Gdef,
    Gsub,
    Gpos,
    Morx,
    Fvar,
    Avar,
    Gvar,
    Hvar,
    Mvar,
}

const TAGS: [[u8; 4]; 26] = [
    *b"head", *b"hhea", *b"hmtx", *b"maxp", *b"OS/2", *b"post", *b"cmap", *b"glyf", *b"loca",
    *b"CFF ", *b"CFF2", *b"COLR", *b"CPAL", *b"sbix", *b"CBDT", *b"CBLC", *b"name", *b"GDEF",
    *b"GSUB", *b"GPOS", *b"morx", *b"fvar", *b"avar", *b"gvar", *b"HVAR", *b"MVAR",
];

#[derive(Clone, Copy)]
struct Charmap {
    offset: usize,
    format: u16,
    symbol: bool,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Metrics {
    pub(crate) units_per_em: u16,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) leading: f32,
    pub(crate) underline_offset: f32,
    pub(crate) strikeout_offset: f32,
    pub(crate) stroke_size: f32,
}

impl Metrics {
    pub(crate) fn scale(self, size: f32) -> Metrics {
        let factor = if self.units_per_em == 0 {
            1.0
        } else {
            size / f32::from(self.units_per_em)
        };
        Metrics {
            ascent: self.ascent * factor,
            descent: self.descent * factor,
            leading: self.leading * factor,
            underline_offset: self.underline_offset * factor,
            strikeout_offset: self.strikeout_offset * factor,
            stroke_size: self.stroke_size * factor,
            ..self
        }
    }
}

pub(crate) struct Tables {
    spans: [Span; TAGS.len()],
    charmap: Option<Charmap>,
    long_metrics: u16,
    units_per_em: u16,
    coordinates: Box<[i16]>,
}

fn start(data: &[u8], index: u32) -> Option<usize> {
    if data.get(..4)? == b"ttcf" {
        if index >= be::u32(data, 8)? {
            return None;
        }
        return Some(be::u32(data, 12 + index as usize * 4)? as usize);
    }
    (index == 0).then_some(0)
}

fn span(data: &[u8], base: usize, tag: [u8; 4]) -> Option<Span> {
    let count = usize::from(be::u16(data, base.checked_add(4)?)?);
    let records = base.checked_add(12)?;
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = usize::midpoint(low, high);
        let record = records.checked_add(middle.checked_mul(16)?)?;
        let found = data.get(record..record.checked_add(4)?)?;
        match tag.as_slice().cmp(found) {
            std::cmp::Ordering::Less => high = middle,
            std::cmp::Ordering::Greater => low = middle + 1,
            std::cmp::Ordering::Equal => {
                let start = be::u32(data, record + 8)?;
                let end = start.checked_add(be::u32(data, record + 12)?)?;
                return Some(Span { start, end });
            }
        }
    }
    None
}

fn unicode(platform: u16, encoding: u16) -> bool {
    matches!((platform, encoding), (0, _) | (3, 1 | 10))
}

fn charmap(data: &[u8], cmap: Span) -> Option<Charmap> {
    let base = cmap.start as usize;
    let count = be::u16(data, base + 2)?;
    let mut best = None;
    for record in 0..usize::from(count) {
        let at = base + 4 + record * 8;
        let platform = be::u16(data, at)?;
        let encoding = be::u16(data, at + 2)?;
        let offset = base.checked_add(be::u32(data, at + 4)? as usize)?;
        let format = be::u16(data, offset)?;
        if format != 4 && format != 12 {
            continue;
        }
        if platform == 3 && encoding == 0 {
            return Some(Charmap {
                offset,
                format,
                symbol: true,
            });
        }
        if unicode(platform, encoding) && (format == 12 || best.is_none()) {
            best = Some(Charmap {
                offset,
                format,
                symbol: false,
            });
        }
    }
    best
}

fn segment(data: &[u8], offset: usize, c: u32) -> Option<u16> {
    let c = u16::try_from(c).ok().filter(|&c| c != u16::MAX)?;
    let doubled = usize::from(be::u16(data, offset + 6)?);
    data.get(offset..offset + 16 + doubled * 4)?;
    let ends = offset + 14;
    let starts = ends + doubled + 2;
    let deltas = starts + doubled;
    let ranges = deltas + doubled;
    let (mut low, mut high) = (0, doubled / 2);
    while low < high {
        let middle = usize::midpoint(low, high);
        let start = be::u16(data, starts + middle * 2)?;
        if c < start {
            high = middle;
        } else if c > be::u16(data, ends + middle * 2)? {
            low = middle + 1;
        } else {
            let range = usize::from(be::u16(data, ranges + middle * 2)?);
            let delta = i32::from(be::i16(data, deltas + middle * 2)?);
            if range == 0 {
                return Some((i32::from(c) + delta) as u16);
            }
            let at = ranges + middle * 2 + range + usize::from(c - start) * 2;
            let id = be::u16(data, at).unwrap_or(0);
            return Some(if id == 0 {
                0
            } else {
                (i32::from(id) + delta) as u16
            });
        }
    }
    None
}

fn group(data: &[u8], offset: usize, c: u32) -> Option<u16> {
    let count = be::u32(data, offset + 12).unwrap_or(0) as usize;
    data.get(offset + 16..offset + 16 + count.checked_mul(12)?)?;
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = usize::midpoint(low, high);
        let record = offset + 16 + middle * 12;
        let start = be::u32(data, record)?;
        if c < start {
            high = middle;
        } else if c > be::u32(data, record + 4)? {
            low = middle + 1;
        } else {
            return Some(
                c.wrapping_sub(start)
                    .wrapping_add(be::u32(data, record + 8)?) as u16,
            );
        }
    }
    None
}

fn segments(data: &[u8], offset: usize) -> Option<Vec<(u32, u32)>> {
    let doubled = usize::from(be::u16(data, offset + 6)?);
    data.get(offset..offset + 16 + doubled * 4)?;
    let ends = offset + 14;
    let starts = ends + doubled + 2;
    (0..doubled / 2)
        .map(|segment| {
            Some((
                u32::from(be::u16(data, starts + segment * 2)?),
                u32::from(be::u16(data, ends + segment * 2)?),
            ))
        })
        .collect()
}

fn groups(data: &[u8], offset: usize) -> Option<Vec<(u32, u32)>> {
    let count = be::u32(data, offset + 12)? as usize;
    let records = data.get(offset + 16..offset + 16 + count.checked_mul(12)?)?;
    records
        .as_chunks::<12>()
        .0
        .iter()
        .map(|record| Some((be::u32(record, 0)?, be::u32(record, 4)?)))
        .collect()
}

impl Tables {
    pub(crate) fn read(data: &[u8], index: u32) -> Option<Tables> {
        let base = start(data, index)?;
        if !matches!(data.get(base..base + 4)?, [0, 1, 0, 0] | b"OTTO" | b"true") {
            return None;
        }
        let spans = TAGS.map(|tag| span(data, base, tag).unwrap_or_default());
        let get = |tag: Tag| data.get(spans[tag as usize].range());
        let charmap = get(Tag::Cmap).and_then(|_| charmap(data, spans[Tag::Cmap as usize]));
        Some(Tables {
            long_metrics: get(Tag::Hhea).map_or(1, |hhea| be::u16(hhea, 34).unwrap_or(0)),
            units_per_em: get(Tag::Head).map_or(0, |head| be::u16(head, 18).unwrap_or(0)),
            spans,
            charmap,
            coordinates: Box::default(),
        })
    }

    pub(crate) fn vary(self, data: &[u8], weight: u16) -> Tables {
        let coordinates = self
            .table(data, Tag::Fvar)
            .and_then(|fvar| variation::coordinates(fvar, self.table(data, Tag::Avar), weight));
        Tables {
            coordinates: coordinates.unwrap_or_default(),
            ..self
        }
    }

    pub(crate) fn coordinates(&self) -> &[i16] {
        &self.coordinates
    }

    pub(crate) fn table<'a>(&self, data: &'a [u8], tag: Tag) -> Option<&'a [u8]> {
        let span = self.spans[tag as usize];
        if span.start == 0 && span.end == 0 {
            return None;
        }
        data.get(span.range())
    }

    pub(crate) fn offset(&self, tag: Tag) -> u32 {
        self.spans[tag as usize].start
    }

    pub(crate) fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    pub(crate) fn factor(&self, size: f32) -> f32 {
        if self.units_per_em == 0 {
            1.0
        } else {
            size / f32::from(self.units_per_em)
        }
    }

    pub(crate) fn glyph(&self, data: &[u8], c: char) -> u16 {
        let Some(charmap) = self.charmap else {
            return 0;
        };
        let find = |c: u32| {
            match charmap.format {
                4 => segment(data, charmap.offset, c),
                _ => group(data, charmap.offset, c),
            }
            .unwrap_or(0)
        };
        let glyph = find(u32::from(c));
        if glyph == 0 && charmap.symbol && u32::from(c) <= 0xFF {
            return find(u32::from(c) + 0xF000);
        }
        glyph
    }

    pub(crate) fn chars(&self, data: &[u8]) -> impl Iterator<Item = char> + use<> {
        let symbols = self
            .charmap
            .filter(|charmap| charmap.symbol)
            .map(|_| (0, 0xFF));
        let ranges = self
            .charmap
            .and_then(|charmap| match charmap.format {
                4 => segments(data, charmap.offset),
                _ => groups(data, charmap.offset),
            })
            .unwrap_or_default();
        let mut next = 0;
        symbols
            .into_iter()
            .chain(ranges)
            .flat_map(move |(start, end)| {
                let start = start.max(next);
                let end = end.min(u32::from(char::MAX));
                next = next.max(end + 1);
                start..=end
            })
            .filter_map(char::from_u32)
    }

    pub(crate) fn colored(&self, data: &[u8]) -> bool {
        [Tag::Colr, Tag::Sbix, Tag::Cbdt]
            .into_iter()
            .any(|tag| self.table(data, tag).is_some())
    }

    pub(crate) fn advance(&self, data: &[u8], glyph: u16) -> f32 {
        let width = f32::from(self.width(data, glyph));
        if self.coordinates.is_empty() {
            return width;
        }
        match self.table(data, Tag::Hvar) {
            Some(hvar) => width + variation::advance(hvar, &self.coordinates, glyph).unwrap_or(0.0),
            None => glyf::advance(data, self, glyph).unwrap_or(width),
        }
    }

    pub(crate) fn width(&self, data: &[u8], glyph: u16) -> u16 {
        let Some(hmtx) = self.table(data, Tag::Hmtx) else {
            return 0;
        };
        let record = if glyph < self.long_metrics {
            usize::from(glyph)
        } else {
            usize::from(self.long_metrics.wrapping_sub(1))
        };
        be::u16(hmtx, record * 4).unwrap_or(0)
    }

    pub(crate) fn bearing(&self, data: &[u8], glyph: u16) -> i32 {
        let Some(hmtx) = self.table(data, Tag::Hmtx) else {
            return 0;
        };
        let long = usize::from(self.long_metrics);
        if hmtx.len() < long * 4 {
            return 0;
        }
        let index = usize::from(glyph);
        let at = if index < long {
            index * 4 + 2
        } else {
            long * 4 + (index - long) * 2
        };
        be::i16(hmtx, at).map_or(0, i32::from)
    }

    pub(crate) fn metrics(&self, data: &[u8]) -> Metrics {
        let mut metrics = Metrics {
            units_per_em: 1,
            ..Metrics::default()
        };
        let (Some(head), Some(_)) = (self.table(data, Tag::Head), self.table(data, Tag::Maxp))
        else {
            return metrics;
        };
        let field = |table: &[u8], at| f32::from(be::i16(table, at).unwrap_or(0));
        let mvar = self
            .table(data, Tag::Mvar)
            .filter(|_| !self.coordinates.is_empty());
        let shift = |tag: &[u8; 4]| {
            mvar.and_then(|mvar| variation::metric(mvar, &self.coordinates, *tag))
                .unwrap_or(0.0)
        };
        metrics.units_per_em = be::u16(head, 18).unwrap_or(0);
        let mut lines = false;
        if let Some(os2) = self.table(data, Tag::Os2) {
            metrics.strikeout_offset = field(os2, 28) + shift(b"stro");
            metrics.stroke_size = field(os2, 26) + shift(b"strs");
            if be::u16(os2, 62).unwrap_or(0) & 0x80 != 0 {
                let ascent = be::i16(os2, 68).unwrap_or(0);
                metrics.ascent = f32::from(ascent);
                metrics.descent = f32::from(be::i16(os2, 70).unwrap_or(0).wrapping_neg());
                metrics.leading = field(os2, 72);
                lines = ascent != 0;
            }
        }
        if let Some(hhea) = self.table(data, Tag::Hhea)
            && !lines
        {
            metrics.ascent = field(hhea, 4);
            metrics.descent = f32::from(be::i16(hhea, 6).unwrap_or(0).wrapping_neg());
            metrics.leading = field(hhea, 8);
        }
        if let Some(post) = self.table(data, Tag::Post) {
            metrics.underline_offset = field(post, 8) + shift(b"undo");
            metrics.stroke_size = field(post, 10) + shift(b"unds");
        }
        metrics.ascent += shift(b"hasc");
        metrics.descent -= shift(b"hdsc");
        metrics.leading += shift(b"hlgp");
        metrics
    }
}
