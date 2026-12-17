use std::cmp::Ordering;

use super::be;
use super::glyphs::Buffer;

const fn tag(name: [u8; 4]) -> u32 {
    u32::from_be_bytes(name)
}

const DFLT: u32 = tag(*b"DFLT");
const LATN: u32 = tag(*b"latn");
const LIGATING: [u32; 3] = [tag(*b"calt"), tag(*b"liga"), tag(*b"clig")];
const BASIC: [u32; 11] = [
    tag(*b"calt"),
    tag(*b"ccmp"),
    tag(*b"clig"),
    tag(*b"liga"),
    tag(*b"locl"),
    tag(*b"rvrn"),
    tag(*b"curs"),
    tag(*b"dist"),
    tag(*b"kern"),
    tag(*b"mark"),
    tag(*b"mkmk"),
];
const JOINING: [(u32, u8); 10] = [
    (tag(*b"isol"), 1),
    (tag(*b"init"), 2),
    (tag(*b"medi"), 4),
    (tag(*b"fina"), 8),
    (tag(*b"med2"), 16),
    (tag(*b"fin2"), 32),
    (tag(*b"fin3"), 64),
    (tag(*b"ljmo"), 1),
    (tag(*b"vjmo"), 2),
    (tag(*b"tjmo"), 4),
];
const MAX_FEATURES: usize = 256;
const MAX_NESTED: usize = 4;
const MAX_SEQUENCE: usize = 32;

pub(crate) fn fits(data: &[u8], offset: usize, len: usize) -> bool {
    offset < data.len() && data.len() - offset >= len
}

fn u16_at(data: &[u8], at: usize) -> Option<usize> {
    be::u16(data, at).map(usize::from)
}

fn valid_coverage(data: &[u8], offset: u32) -> bool {
    if offset == 0 {
        return false;
    }
    let base = offset as usize;
    match (be::u16(data, base), be::u16(data, base + 2)) {
        (Some(_), Some(0)) => false,
        (Some(1), Some(len)) => fits(data, base + 4, usize::from(len) * 2),
        (Some(2), Some(len)) => fits(data, base + 4, usize::from(len) * 6),
        _ => false,
    }
}

pub(crate) fn search(
    len: usize,
    mut probe: impl FnMut(usize) -> Option<Ordering>,
) -> Option<usize> {
    let (mut low, mut high) = (0, len);
    while low < high {
        let middle = usize::midpoint(low, high);
        match probe(middle)? {
            Ordering::Less => high = middle,
            Ordering::Greater => low = middle + 1,
            Ordering::Equal => return Some(middle),
        }
    }
    None
}

fn ranged(data: &[u8], records: usize, len: usize, glyph: u16) -> Option<(u16, usize)> {
    let found = search(len, |index| {
        let record = records + index * 6;
        let start = be::u16(data, record)?;
        Some(if glyph < start {
            Ordering::Less
        } else if glyph > be::u16(data, record + 2)? {
            Ordering::Greater
        } else {
            Ordering::Equal
        })
    })?;
    let record = records + found * 6;
    Some((be::u16(data, record)?, record))
}

fn covered(data: &[u8], offset: usize, glyph: u16) -> Option<u16> {
    let len = u16_at(data, offset + 2)?;
    match be::u16(data, offset)? {
        1 => search(len, |index| {
            Some(glyph.cmp(&be::u16(data, offset + 4 + index * 2)?))
        })
        .map(|index| index as u16),
        2 => {
            let (start, record) = ranged(data, offset + 4, len, glyph)?;
            Some(be::u16(data, record + 4)?.wrapping_add(glyph.wrapping_sub(start)))
        }
        _ => None,
    }
}

fn coverage(data: &[u8], offset: usize, glyph: u16) -> Option<u16> {
    if offset == 0 {
        return None;
    }
    let len = u16_at(data, offset + 2)?;
    match be::u16(data, offset)? {
        1 if fits(data, offset + 4, len * 2) => covered(data, offset, glyph),
        2 if fits(data, offset + 4, len * 6) => covered(data, offset, glyph),
        _ => None,
    }
}

fn classdef(data: &[u8], offset: usize, glyph: u16) -> u16 {
    if offset == 0 {
        return 0;
    }
    match be::u16(data, offset).unwrap_or(0) {
        1 => {
            let start = be::u16(data, offset + 2).unwrap_or(0);
            let end = start
                .wrapping_add(be::u16(data, offset + 4).unwrap_or(0))
                .wrapping_sub(1);
            if (start..=end).contains(&glyph) {
                be::u16(data, offset + 6 + usize::from(glyph - start) * 2).unwrap_or(0)
            } else {
                0
            }
        }
        2 => {
            let len = u16_at(data, offset + 2).unwrap_or(0);
            if !fits(data, offset + 4, len * 6) {
                return 0;
            }
            ranged(data, offset + 4, len, glyph)
                .and_then(|(_, record)| be::u16(data, record + 4))
                .unwrap_or(0)
        }
        _ => 0,
    }
}

pub(crate) struct Gdef<'a> {
    data: &'a [u8],
    classes: usize,
    mark_classes: usize,
    mark_sets: usize,
}

impl<'a> Gdef<'a> {
    pub(crate) fn read(file: &'a [u8], offset: u32) -> Gdef<'a> {
        Gdef::parse(file, offset).unwrap_or(Gdef {
            data: &[],
            classes: 0,
            mark_classes: 0,
            mark_sets: 0,
        })
    }

    fn parse(file: &'a [u8], offset: u32) -> Option<Gdef<'a>> {
        if offset == 0 {
            return None;
        }
        let data = file.get(offset as usize..)?;
        let major = be::u16(data, 0)?;
        let minor = be::u16(data, 2)?;
        let classes = u16_at(data, 4)?;
        let mark_classes = u16_at(data, 10)?;
        let mark_sets = if major > 1 || minor >= 2 {
            u16_at(data, 12).unwrap_or(0)
        } else {
            0
        };
        Some(Gdef {
            data,
            classes,
            mark_classes,
            mark_sets,
        })
    }

    fn ok(&self) -> bool {
        !self.data.is_empty()
    }

    fn marks(&self) -> bool {
        self.mark_classes != 0
    }

    fn class(&self, glyph: u16) -> u8 {
        classdef(self.data, self.classes, glyph) as u8
    }

    fn mark_class(&self, glyph: u16) -> u8 {
        classdef(self.data, self.mark_classes, glyph) as u8
    }

    fn mark_set(&self, index: u16) -> Option<u32> {
        if self.mark_sets == 0 {
            return None;
        }
        let index = usize::from(index);
        if index >= u16_at(self.data, self.mark_sets + 2)? {
            return None;
        }
        let offset = be::u32(self.data, self.mark_sets + 4 + index * 4)?;
        let set = (self.mark_sets as u32).wrapping_add(offset);
        (offset != 0 && valid_coverage(self.data, set)).then_some(set)
    }

    fn in_mark_set(&self, set: u32, glyph: u16) -> bool {
        set != 0 && covered(self.data, set as usize, glyph).is_some()
    }

    pub(crate) fn classify(&self, buffer: &mut Buffer) {
        if !self.ok() {
            return;
        }
        for glyph in &mut buffer.glyphs {
            glyph.class = self.class(glyph.id);
            if self.marks() {
                glyph.mark_type = self.mark_class(glyph.id);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Single,
    Multiple,
    Alternate,
    Ligature,
    Context,
    ChainContext,
    Reverse,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Single1,
    Single2,
    Multiple1,
    Alternate1,
    Ligature1,
    Context1,
    Context2,
    Context3,
    Chain1,
    Chain2,
    Chain3,
    Reverse1,
}

#[derive(Clone, Copy)]
struct Subtable {
    offset: usize,
    format: Format,
    coverage: usize,
}

impl Subtable {
    fn read(data: &[u8], offset: usize, kind: Kind, format: u16) -> Option<Subtable> {
        let (format, at) = match (kind, format) {
            (Kind::Single, 1) => (Format::Single1, 2),
            (Kind::Single, 2) => (Format::Single2, 2),
            (Kind::Multiple, 1) => (Format::Multiple1, 2),
            (Kind::Alternate, 1) => (Format::Alternate1, 2),
            (Kind::Ligature, 1) => (Format::Ligature1, 2),
            (Kind::Context, 1) => (Format::Context1, 2),
            (Kind::Context, 2) => (Format::Context2, 2),
            (Kind::Context, 3) => (Format::Context3, 6),
            (Kind::ChainContext, 1) => (Format::Chain1, 2),
            (Kind::ChainContext, 2) => (Format::Chain2, 2),
            (Kind::ChainContext, 3) => {
                let backtrack = u16_at(data, offset + 2)? * 2;
                if be::u16(data, offset + backtrack + 4)? == 0 {
                    return None;
                }
                (Format::Chain3, backtrack + 6)
            }
            (Kind::Reverse, 1) => (Format::Reverse1, 2),
            _ => return None,
        };
        let coverage = u16_at(data, offset + at)?;
        valid_coverage(data, offset as u32 + coverage as u32).then_some(Subtable {
            offset,
            format,
            coverage,
        })
    }

    fn covers(&self, data: &[u8], glyph: u16) -> Option<u16> {
        covered(data, self.offset + self.coverage, glyph)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Skip {
    flags: u8,
    mask: u8,
    mark_check: u8,
    mark_class: u8,
    mark_set: u32,
}

#[derive(Clone, Copy, Default)]
struct Covering {
    first: u16,
    span: u16,
    words: usize,
    signature: [u64; 4],
}

#[derive(Clone, Copy)]
struct Lookup {
    kind: Kind,
    feature: u16,
    skip: Skip,
    extension: bool,
    offset: usize,
    count: usize,
    subtables: (usize, usize),
    covering: Covering,
}

impl Lookup {
    fn read(data: &[u8], list: usize, index: u16, mask: u8, gdef: Option<&Gdef>) -> Option<Lookup> {
        if list == 0 {
            return None;
        }
        let base = list + u16_at(data, list + 2 + usize::from(index) * 2)?;
        let mut kind = be::u16(data, base)? as u8;
        let flag = be::u16(data, base + 2)?;
        let count = u16_at(data, base + 4)?;
        let mark_class = (flag >> 8) as u8;
        let mut mark_check = 0;
        let mut mark_set = 0;
        if flag & 0x8 == 0
            && let Some(gdef) = gdef
        {
            mark_check = u8::from(mark_class != 0 && gdef.marks());
            if gdef.ok() && flag & 0x10 != 0 {
                let set = be::u16(data, base + 6 + count * 2)?;
                mark_check = 1;
                mark_set = gdef.mark_set(set).unwrap_or(0);
            }
        }
        let extension = kind == 7;
        if extension && count > 0 {
            let first = base + u16_at(data, base + 6)?;
            kind = be::u16(data, first + 2)? as u8;
        }
        let kind = match kind {
            1 => Kind::Single,
            2 => Kind::Multiple,
            3 => Kind::Alternate,
            4 => Kind::Ligature,
            5 => Kind::Context,
            6 => Kind::ChainContext,
            8 => Kind::Reverse,
            _ => return None,
        };
        Some(Lookup {
            kind,
            feature: 0,
            skip: Skip {
                flags: (flag as u8 & 0b1110) | (1 << 5),
                mask,
                mark_check,
                mark_class,
                mark_set,
            },
            extension,
            offset: base,
            count,
            subtables: (0, 0),
            covering: Covering::default(),
        })
    }

    fn subtable(&self, data: &[u8], index: usize) -> Option<usize> {
        let offset = self.offset + u16_at(data, self.offset + 6 + index * 2)?;
        if self.extension {
            return Some(offset + be::u32(data, offset + 4)? as usize);
        }
        Some(offset)
    }
}

#[derive(Default)]
struct Coverage {
    seen: Vec<u64>,
    list: Vec<u16>,
    min: u16,
    max: u16,
}

impl Coverage {
    fn begin(&mut self) {
        self.list.clear();
        self.seen.fill(0);
        self.min = u16::MAX;
        self.max = 0;
    }

    fn add(&mut self, glyph: u16) {
        let index = usize::from(glyph) / 64;
        let bit = 1 << (glyph & 0x3f);
        if index >= self.seen.len() {
            self.seen.resize(index + 8, 0);
        }
        if self.seen[index] & bit != 0 {
            return;
        }
        self.seen[index] |= bit;
        self.list.push(glyph);
        self.min = self.min.min(glyph);
        self.max = self.max.max(glyph);
    }

    fn collect(&mut self, data: &[u8], offset: usize) -> Option<()> {
        let len = u16_at(data, offset + 2)?;
        match be::u16(data, offset)? {
            1 => {
                if !fits(data, offset + 4, len * 2) {
                    return None;
                }
                for index in 0..len {
                    self.add(be::u16(data, offset + 4 + index * 2)?);
                }
            }
            2 => {
                for index in 0..len {
                    let record = offset + 4 + index * 6;
                    let first = be::u16(data, record)?;
                    let last = be::u16(data, record + 2)?;
                    for glyph in first..=last {
                        self.add(glyph);
                    }
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn finish(&self, words: &mut Vec<u64>) -> Covering {
        let base = words.len();
        let span = self.max.wrapping_sub(self.min);
        words.resize(base + (usize::from(span) + 1).div_ceil(64), 0);
        let mut signature = [0; 4];
        for &glyph in &self.list {
            let bit = glyph - self.min;
            words[base + usize::from(bit) / 64] |= 1 << (bit & 0x3f);
            signature[usize::from(glyph & 0xff) / 64] |= 1 << (glyph & 0x3f);
        }
        Covering {
            first: self.min,
            span,
            words: base,
            signature,
        }
    }
}

pub(crate) struct Store {
    gsub: usize,
    lookups: Vec<Lookup>,
    subtables: Vec<Subtable>,
    words: Vec<u64>,
}

fn script(data: &[u8], table: usize, wanted: u32) -> Option<usize> {
    if table == 0 {
        return None;
    }
    let scripts = table + u16_at(data, table + 4)?;
    let index = search(u16_at(data, scripts)?, |index| {
        Some(wanted.cmp(&be::u32(data, scripts + 2 + index * 6)?))
    })?;
    Some(scripts + u16_at(data, scripts + 2 + index * 6 + 4)?)
}

fn default_language(data: &[u8], script: usize) -> Option<usize> {
    if script == 0 {
        return None;
    }
    match u16_at(data, script)? {
        0 => None,
        offset => Some(script + offset),
    }
}

fn language(data: &[u8], table: usize) -> Option<usize> {
    match script(data, table, LATN) {
        Some(found) => default_language(data, found),
        None => default_language(data, script(data, table, DFLT)?),
    }
}

impl Store {
    pub(crate) fn build(data: &[u8], gdef: &Gdef, gsub: u32) -> Option<Store> {
        let gsub = gsub as usize;
        let language = language(data, gsub)?;
        let mut store = Store {
            gsub,
            lookups: Vec::new(),
            subtables: Vec::new(),
            words: Vec::new(),
        };
        let mut features = Vec::new();
        store.collect(data, gdef, language, &mut features);
        features.sort_unstable_by_key(|feature: &(u32, u16)| feature.0);
        let mut mask = [0u64; 4];
        for wanted in BASIC {
            if let Ok(index) = features.binary_search_by(|feature| feature.0.cmp(&wanted)) {
                let bit = features[index].1;
                mask[usize::from(bit) / 64] |= 1 << (bit & 0x3f);
            }
        }
        store.lookups.retain(|lookup| {
            mask[usize::from(lookup.feature) / 64] & (1 << (lookup.feature & 0x3f)) != 0
        });
        Some(store)
    }

    fn collect(
        &mut self,
        data: &[u8],
        gdef: &Gdef,
        language: usize,
        features: &mut Vec<(u32, u16)>,
    ) -> Option<()> {
        let gdef = gdef.ok().then_some(gdef);
        let base = self.gsub;
        let list = u16_at(data, base + 8)? + base;
        let records = u16_at(data, base + 6)? + base;
        let count = u16_at(data, language + 4)?.min(MAX_FEATURES);
        let mut indices: Vec<(u16, u16, u8)> = Vec::new();
        for (bit, at) in (0u16..).zip(0..count) {
            let record = records + 2 + u16_at(data, language + 6 + at * 2)? * 6;
            let name = be::u32(data, record)?;
            let mask = JOINING
                .iter()
                .find(|joining| joining.0 == name)
                .map_or(0, |joining| joining.1);
            features.push((name, bit));
            let feature = records + u16_at(data, record + 4)?;
            for index in 0..u16_at(data, feature + 2)? {
                indices.push((be::u16(data, feature + 4 + index * 2)?, bit, mask));
            }
        }
        indices.sort_unstable_by_key(|index| index.0);
        let mut coverage = Coverage::default();
        let mut previous = None;
        for &(index, feature, mask) in &indices {
            if previous == Some(index) {
                let mut lookup = *self.lookups.last()?;
                lookup.feature = feature;
                self.lookups.push(lookup);
                continue;
            }
            let Some(mut lookup) = Lookup::read(data, list, index, mask, gdef) else {
                continue;
            };
            let start = self.subtables.len();
            coverage.begin();
            if self.subtables(data, &mut coverage, &mut lookup) == Some(true) {
                lookup.covering = coverage.finish(&mut self.words);
                lookup.feature = feature;
                self.lookups.push(lookup);
                previous = Some(index);
            } else {
                self.subtables.truncate(start);
            }
        }
        Some(())
    }

    fn subtables(
        &mut self,
        data: &[u8],
        coverage: &mut Coverage,
        lookup: &mut Lookup,
    ) -> Option<bool> {
        let start = self.subtables.len();
        if start >= usize::from(u16::MAX) {
            return None;
        }
        for index in 0..lookup.count {
            let offset = lookup.subtable(data, index)?;
            let format = be::u16(data, offset)?;
            if let Some(subtable) = Subtable::read(data, offset, lookup.kind, format) {
                coverage.collect(data, subtable.offset + subtable.coverage)?;
                self.subtables.push(subtable);
            }
        }
        let end = self.subtables.len();
        if end >= usize::from(u16::MAX) {
            return None;
        }
        lookup.subtables = (start, end);
        Some(end > start)
    }

    fn test(&self, covering: &Covering, glyph: u16) -> bool {
        let bit = glyph.wrapping_sub(covering.first);
        bit <= covering.span
            && self
                .words
                .get(covering.words + usize::from(bit) / 64)
                .is_some_and(|word| word & (1 << (bit & 0x3f)) != 0)
    }

    pub(crate) fn apply(&self, data: &[u8], gdef: &Gdef, buffer: &mut Buffer) {
        if self.lookups.is_empty() {
            return;
        }
        let mut apply = Apply {
            data,
            gsub: self.gsub,
            gdef,
            store: self,
            end: buffer.glyphs.len(),
            buffer,
            skip: Skip::default(),
            state: State::default(),
            stack: [State::default(); MAX_NESTED],
            top: 0,
            ids: [0; MAX_SEQUENCE],
            indices: [0; MAX_SEQUENCE],
            seen: [0; 4],
        };
        for index in 0..apply.buffer.glyphs.len() {
            apply.note(apply.buffer.glyphs[index].id);
        }
        for lookup in &self.lookups {
            if apply.meets(&lookup.covering.signature) {
                apply.lookup(lookup);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct State {
    skip: Skip,
    cur: usize,
    end: usize,
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8], at: usize) -> Option<Cursor<'a>> {
        (at <= data.len()).then_some(Cursor { data, at })
    }

    fn u16(&mut self) -> Option<usize> {
        let value = u16_at(self.data, self.at)?;
        self.at += 2;
        Some(value)
    }

    fn array(&mut self, len: usize) -> Option<Array<'a>> {
        if self.data.len() - self.at < len * 2 {
            return None;
        }
        let array = Array {
            data: self.data,
            at: self.at,
            len,
        };
        self.at += len * 2;
        Some(array)
    }

    fn skip(&mut self, len: usize) {
        if self.at + len <= self.data.len() {
            self.at += len;
        }
    }
}

#[derive(Clone, Copy)]
struct Array<'a> {
    data: &'a [u8],
    at: usize,
    len: usize,
}

impl Array<'_> {
    fn get(&self, index: usize) -> Option<u16> {
        if index >= self.len {
            return None;
        }
        be::u16(self.data, self.at + index * 2)
    }
}

struct Apply<'a, 'b> {
    data: &'a [u8],
    gsub: usize,
    gdef: &'a Gdef<'a>,
    store: &'a Store,
    buffer: &'b mut Buffer,
    end: usize,
    skip: Skip,
    state: State,
    stack: [State; MAX_NESTED],
    top: usize,
    ids: [u16; MAX_SEQUENCE],
    indices: [usize; MAX_SEQUENCE],
    seen: [u64; 4],
}

impl Apply<'_, '_> {
    fn note(&mut self, id: u16) {
        self.seen[usize::from(id & 0xff) / 64] |= 1 << (id & 0x3f);
    }

    fn meets(&self, signature: &[u64; 4]) -> bool {
        self.seen
            .iter()
            .zip(signature)
            .any(|(seen, wanted)| seen & wanted != 0)
    }

    fn skipped(&self, class: u8, mask: u8) -> bool {
        let skip = &self.state.skip;
        skip.flags & 1u8.wrapping_shl(u32::from(class)) != 0 || mask != 0
    }

    fn refresh(&mut self, start: usize, end: usize) {
        let skip = self.state.skip;
        for index in start..end {
            let glyph = self.buffer.glyphs[index];
            let mut skipped = self.skipped(glyph.class, skip.mask);
            if skip.mark_check != 0 && !skipped && glyph.class == 3 {
                skipped = if skip.mark_set != 0 {
                    !self.gdef.in_mark_set(skip.mark_set, glyph.id)
                } else {
                    glyph.mark_type != skip.mark_class
                };
            }
            self.buffer.glyphs[index].skip = skipped;
        }
    }

    fn switch(&mut self) {
        if self.state.skip == self.skip {
            return;
        }
        self.skip = self.state.skip;
        self.refresh(0, self.buffer.glyphs.len());
    }

    fn update_range(&mut self, start: usize, end: usize) {
        for index in start..end {
            let id = self.buffer.glyphs[index].id;
            self.note(id);
            let class = self.gdef.class(id);
            let glyph = &mut self.buffer.glyphs[index];
            glyph.class = class;
            if self.gdef.marks() {
                glyph.mark_type = if class == 3 {
                    self.gdef.mark_class(id)
                } else {
                    0
                };
            }
        }
        self.refresh(start, end);
    }

    fn update(&mut self, index: usize) {
        let skip = self.state.skip;
        let id = self.buffer.glyphs[index].id;
        self.note(id);
        let class = self.gdef.class(id);
        let mut skipped = self.skipped(class, skip.mask);
        let mark_type = if class == 3 {
            let mark_type = self.gdef.mark_class(id);
            if skip.mark_check != 0 && !skipped {
                skipped = if skip.mark_set != 0 {
                    !self.gdef.in_mark_set(skip.mark_set, id)
                } else {
                    mark_type != skip.mark_class
                };
            }
            mark_type
        } else {
            0
        };
        let glyph = &mut self.buffer.glyphs[index];
        glyph.class = class;
        glyph.skip = skipped;
        glyph.mark_type = mark_type;
    }

    fn ignored(&self, index: usize) -> bool {
        self.buffer.glyphs[index].skip
    }

    fn next(&self, index: usize) -> Option<usize> {
        (index + 1..self.state.end).find(|&i| !self.ignored(i))
    }

    fn previous(&self, index: usize) -> Option<usize> {
        (0..index).rev().find(|&i| !self.ignored(i))
    }

    fn first(&mut self) -> bool {
        while self.state.cur < self.state.end && self.ignored(self.state.cur) {
            self.state.cur += 1;
        }
        self.state.cur < self.state.end
    }

    fn last(&mut self) -> bool {
        if self.state.end == 0 {
            return false;
        }
        self.state.cur = self.state.end - 1;
        while self.ignored(self.state.cur) {
            if self.state.cur == 0 {
                return false;
            }
            self.state.cur -= 1;
        }
        true
    }

    fn step(&mut self) -> bool {
        self.state.cur += 1;
        self.first()
    }

    fn seek(&mut self, index: usize) -> bool {
        if !self.first() {
            return false;
        }
        (0..index).all(|_| self.step())
    }

    fn gather(&mut self, len: usize) -> bool {
        if self.state.end - self.state.cur < len + 1 {
            return false;
        }
        let mut collected = 0;
        for index in self.state.cur + 1..self.state.end {
            if !self.ignored(index) {
                self.indices[collected] = index;
                self.ids[collected] = self.buffer.glyphs[index].id;
                collected += 1;
                if collected == len {
                    return true;
                }
            }
        }
        false
    }

    fn extend(&mut self, count: usize) {
        self.end = self.end.wrapping_add(count);
        self.state.end = self.state.end.wrapping_add(count);
        self.state.cur = self.state.cur.wrapping_add(count);
        for state in &mut self.stack[..self.top] {
            state.end = state.end.wrapping_add(count);
            state.cur = state.cur.wrapping_add(count);
        }
    }

    fn backtrack(&self, start: usize, len: usize, test: impl Fn(usize, u16) -> bool) -> Option<()> {
        let mut index = start;
        for position in 0..len {
            index = self.previous(index)?;
            if !test(position, self.buffer.glyphs[index].id) {
                return None;
            }
        }
        Some(())
    }

    fn sequence(
        &self,
        start: usize,
        len: usize,
        test: impl Fn(usize, u16) -> bool,
    ) -> Option<usize> {
        let mut index = start;
        for position in 0..len {
            index = self.next(index)?;
            if !test(position, self.buffer.glyphs[index].id) {
                return None;
            }
        }
        Some(index)
    }

    fn class(&self, offset: usize, glyph: u16) -> u16 {
        classdef(self.data, offset, glyph)
    }

    fn covers(&self, offset: usize, glyph: u16) -> bool {
        coverage(self.data, offset, glyph).is_some()
    }

    fn try_subtables(&mut self, lookup: &Lookup, index: usize, id: u16) {
        let (start, end) = lookup.subtables;
        for subtable in &self.store.subtables[start..end] {
            if let Some(found) = subtable.covers(self.data, id)
                && self.subtable(subtable, usize::from(found), index, id) == Some(true)
            {
                return;
            }
        }
    }

    fn lookup(&mut self, lookup: &Lookup) -> Option<()> {
        self.state.skip = lookup.skip;
        self.state.cur = 0;
        self.state.end = self.end;
        self.switch();
        if lookup.kind == Kind::Reverse {
            if !self.last() {
                return Some(());
            }
            loop {
                let index = self.state.cur;
                let glyph = self.buffer.glyphs.get(index)?;
                if !glyph.skip && self.store.test(&lookup.covering, glyph.id) {
                    self.try_subtables(lookup, index, glyph.id);
                }
                if self.state.cur == 0 {
                    return Some(());
                }
                self.state.cur -= 1;
            }
        }
        if !self.seek(0) {
            return Some(());
        }
        while self.state.cur < self.state.end {
            let index = self.state.cur;
            let glyph = self.buffer.glyphs.get(index)?;
            if !glyph.skip && self.store.test(&lookup.covering, glyph.id) {
                self.try_subtables(lookup, index, glyph.id);
            }
            self.state.cur = self.state.cur.wrapping_add(1);
        }
        Some(())
    }

    fn nested(&mut self, index: u16, cur: usize, end: usize, first: usize) -> Option<bool> {
        if self.top == MAX_NESTED {
            return None;
        }
        let list = self.gsub + u16_at(self.data, self.gsub + 8)?;
        let lookup = Lookup::read(self.data, list, index, 0, Some(self.gdef))?;
        self.stack[self.top] = self.state;
        self.top += 1;
        let applied = self.uncached(&lookup, cur, end + 1, first);
        self.top -= 1;
        self.state = self.stack[self.top];
        applied
    }

    fn uncached(&mut self, lookup: &Lookup, cur: usize, end: usize, first: usize) -> Option<bool> {
        self.state.cur = cur;
        self.state.end = end.min(self.buffer.glyphs.len());
        let found = if lookup.kind == Kind::Reverse {
            self.last()
        } else {
            self.seek(first)
        };
        if !found {
            return Some(false);
        }
        let cur = self.state.cur;
        let id = self.buffer.glyphs[cur].id;
        for index in 0..lookup.count {
            let offset = lookup.subtable(self.data, index)?;
            let format = be::u16(self.data, offset)?;
            if let Some(subtable) = Subtable::read(self.data, offset, lookup.kind, format)
                && let Some(found) = subtable.covers(self.data, id)
                && self.subtable(&subtable, usize::from(found), cur, id) == Some(true)
            {
                return Some(true);
            }
        }
        Some(false)
    }

    fn contextual(&mut self, mut cursor: Cursor, count: usize, end: usize) -> Option<()> {
        let mut applied = false;
        let start = self.state.cur;
        for _ in 0..count {
            let first = cursor.u16()?;
            let index = cursor.u16()? as u16;
            if self.nested(index, start, end, first) == Some(true) {
                applied = true;
            }
        }
        if applied {
            self.state.cur = end;
        }
        Some(())
    }

    fn subtable(
        &mut self,
        subtable: &Subtable,
        index: usize,
        cur: usize,
        glyph: u16,
    ) -> Option<bool> {
        let data = self.data;
        let base = subtable.offset;
        match subtable.format {
            Format::Single1 => {
                let delta = be::i16(data, base + 4)?;
                self.buffer
                    .substitute(cur, (i32::from(glyph) + i32::from(delta)) as u16);
                self.update(cur);
                Some(true)
            }
            Format::Single2 => {
                let id = be::u16(data, base + 6 + index * 2)?;
                self.buffer.substitute(cur, id);
                self.update(cur);
                Some(true)
            }
            Format::Multiple1 => {
                let sequence = base + u16_at(data, base + 6 + index * 2)?;
                let len = u16_at(data, sequence)?;
                if len > MAX_SEQUENCE {
                    return Some(false);
                }
                for (at, id) in self.ids[..len].iter_mut().enumerate() {
                    *id = be::u16(data, sequence + 2 + at * 2)?;
                }
                let ids = self.ids;
                self.buffer.replace(cur, &ids[..len]);
                self.update_range(cur, cur + len);
                self.extend(len.wrapping_sub(1));
                Some(true)
            }
            Format::Alternate1 => {
                let offset = u16_at(data, base + 6 + index * 2)?;
                if offset == 0 || u16_at(data, base + offset)? == 0 {
                    return Some(false);
                }
                let id = be::u16(data, base + offset + 2)?;
                self.buffer.substitute(cur, id);
                self.update(cur);
                Some(true)
            }
            Format::Ligature1 => self.ligature(base, index, cur),
            Format::Context1 | Format::Context2 => self.context(base, index, cur, glyph),
            Format::Context3 => {
                let mut cursor = Cursor::new(data, base + 2)?;
                let count = cursor.u16()?.checked_sub(1)?;
                let substitutions = cursor.u16()?;
                cursor.skip(2);
                let input = cursor.array(count)?;
                let end = self.sequence(cur, count, |at, id| {
                    self.covers(base + usize::from(input.get(at).unwrap_or(0)), id)
                })?;
                self.contextual(cursor, substitutions, end);
                Some(true)
            }
            Format::Chain1 | Format::Chain2 => self.chain(base, index, cur, glyph),
            Format::Chain3 => self.chain3(base, cur),
            Format::Reverse1 => {
                let mut cursor = Cursor::new(data, base + 4)?;
                let backtrack = cursor.u16()?;
                if backtrack != 0 {
                    if backtrack > cur {
                        return None;
                    }
                    let array = cursor.array(backtrack)?;
                    self.backtrack(cur, backtrack, |at, id| {
                        self.covers(base + usize::from(array.get(at).unwrap_or(0)), id)
                    })?;
                }
                let lookahead = cursor.u16()?;
                if lookahead != 0 {
                    if lookahead + cur + 1 > self.state.end {
                        return None;
                    }
                    let array = cursor.array(lookahead)?;
                    self.sequence(cur, lookahead, |at, id| {
                        self.covers(base + usize::from(array.get(at).unwrap_or(0)), id)
                    })?;
                }
                let count = cursor.u16()?;
                let id = cursor.array(count)?.get(index)?;
                self.buffer.substitute(cur, id);
                self.note(id);
                Some(true)
            }
        }
    }

    fn ligature(&mut self, base: usize, index: usize, cur: usize) -> Option<bool> {
        let data = self.data;
        let set = base + u16_at(data, base + 6 + index * 2)?;
        let mut gathered = 0;
        for at in 0..u16_at(data, set)? {
            let ligature = set + u16_at(data, set + 2 + at * 2)?;
            let Some(count) = u16_at(data, ligature + 2)?.checked_sub(1) else {
                continue;
            };
            if count >= MAX_SEQUENCE {
                continue;
            }
            if gathered < count {
                if !self.gather(count) {
                    continue;
                }
                gathered = count;
            }
            if !fits(data, ligature + 4, count * 2) {
                return None;
            }
            let matched = (0..count).all(|position| {
                be::u16(data, ligature + 4 + position * 2) == Some(self.ids[position])
            });
            if !matched {
                continue;
            }
            let id = be::u16(data, ligature)?;
            let indices = self.indices;
            self.buffer.ligate(cur, id, &indices[..count]);
            self.update(cur);
            return Some(true);
        }
        None
    }

    fn context(&mut self, base: usize, index: usize, cur: usize, glyph: u16) -> Option<bool> {
        let data = self.data;
        let mut cursor = Cursor::new(data, base + 4)?;
        let classes = if self.formatted(base, 2)? {
            match cursor.u16()? {
                0 => return Some(false),
                offset => Some(base + offset),
            }
        } else {
            None
        };
        let set = match classes {
            Some(classes) => usize::from(self.class(classes, glyph)),
            None => index,
        };
        let count = cursor.u16()?;
        let offset = match cursor.array(count)?.get(set)? {
            0 => return Some(false),
            offset => base + usize::from(offset),
        };
        let mut cursor = Cursor::new(data, offset)?;
        let rules = cursor.u16()?;
        let rule_offsets = cursor.array(rules)?;
        for rule in 0..rules {
            let mut cursor = Cursor::new(data, offset + usize::from(rule_offsets.get(rule)?))?;
            let inputs = cursor.u16()?;
            let substitutions = cursor.u16()?;
            let mut end = cur;
            if inputs > 1 {
                let array = cursor.array(inputs - 1)?;
                let matched = self.sequence(cur, inputs - 1, |at, id| {
                    let wanted = array.get(at).unwrap_or(0);
                    match classes {
                        Some(classes) => self.class(classes, id) == wanted,
                        None => id == wanted,
                    }
                });
                match matched {
                    Some(found) => end = found,
                    None => continue,
                }
            }
            self.contextual(cursor, substitutions, end);
            return Some(true);
        }
        None
    }

    fn formatted(&self, base: usize, format: u16) -> Option<bool> {
        Some(be::u16(self.data, base)? == format)
    }

    fn chain(&mut self, base: usize, index: usize, cur: usize, glyph: u16) -> Option<bool> {
        let data = self.data;
        let mut cursor = Cursor::new(data, base + 4)?;
        let classes = if self.formatted(base, 2)? {
            let backtrack = base + cursor.u16()?;
            let input = match cursor.u16()? {
                0 => return Some(false),
                offset => base + offset,
            };
            let lookahead = base + cursor.u16()?;
            Some((backtrack, input, lookahead))
        } else {
            None
        };
        let set = match classes {
            Some((_, input, _)) => usize::from(self.class(input, glyph)),
            None => index,
        };
        let count = cursor.u16()?;
        let offset = match cursor.array(count)?.get(set)? {
            0 => return Some(false),
            offset => base + usize::from(offset),
        };
        let matches = |classdef: Option<usize>, id: u16, wanted: u16| match classdef {
            Some(classdef) => classdef_value(data, classdef, id) == wanted,
            None => id == wanted,
        };
        let mut cursor = Cursor::new(data, offset)?;
        let rules = cursor.u16()?;
        let rule_offsets = cursor.array(rules)?;
        for rule in 0..rules {
            let mut cursor = Cursor::new(data, offset + usize::from(rule_offsets.get(rule)?))?;
            let backtrack = cursor.u16()?;
            if backtrack != 0 {
                let array = cursor.array(backtrack)?;
                let found = self.backtrack(cur, backtrack, |at, id| {
                    matches(classes.map(|c| c.0), id, array.get(at).unwrap_or(0))
                });
                if found.is_none() {
                    continue;
                }
            }
            let inputs = cursor.u16()?;
            let mut end = cur;
            if inputs > 1 {
                let array = cursor.array(inputs - 1)?;
                let found = self.sequence(cur, inputs - 1, |at, id| {
                    matches(classes.map(|c| c.1), id, array.get(at).unwrap_or(0))
                });
                match found {
                    Some(found) => end = found,
                    None => continue,
                }
            }
            let lookahead = cursor.u16()?;
            if lookahead != 0 {
                let array = cursor.array(lookahead)?;
                let found = self.sequence(end, lookahead, |at, id| {
                    matches(classes.map(|c| c.2), id, array.get(at).unwrap_or(0))
                });
                if found.is_none() {
                    continue;
                }
            }
            let substitutions = cursor.u16()?;
            self.contextual(cursor, substitutions, end);
            return Some(true);
        }
        None
    }

    fn chain3(&mut self, base: usize, cur: usize) -> Option<bool> {
        let data = self.data;
        let mut cursor = Cursor::new(data, base + 2)?;
        let backtrack = cursor.u16()?;
        if backtrack != 0 {
            if backtrack > cur {
                return None;
            }
            let array = cursor.array(backtrack)?;
            self.backtrack(cur, backtrack, |at, id| {
                self.covers(base + usize::from(array.get(at).unwrap_or(0)), id)
            })?;
        }
        let inputs = cursor.u16()?.wrapping_sub(1);
        cursor.skip(2);
        let mut end = cur;
        if inputs != 0 {
            let array = cursor.array(inputs)?;
            end = self.sequence(cur, inputs, |at, id| {
                self.covers(base + usize::from(array.get(at).unwrap_or(0)), id)
            })?;
        }
        let lookahead = cursor.u16()?;
        if lookahead != 0 {
            if lookahead > self.state.end - end {
                return None;
            }
            let array = cursor.array(lookahead)?;
            self.sequence(end, lookahead, |at, id| {
                self.covers(base + usize::from(array.get(at).unwrap_or(0)), id)
            })?;
        }
        let substitutions = cursor.u16()?;
        self.contextual(cursor, substitutions, end);
        Some(true)
    }
}

fn classdef_value(data: &[u8], offset: usize, glyph: u16) -> u16 {
    classdef(data, offset, glyph)
}

fn script_at(data: &[u8], table: usize, index: usize) -> Option<(u32, usize)> {
    if table == 0 {
        return None;
    }
    let scripts = table + u16_at(data, table + 4)?;
    let record = scripts + 2 + index * 6;
    Some((be::u32(data, record)?, scripts + u16_at(data, record + 4)?))
}

fn script_count(data: &[u8], table: usize) -> usize {
    if table == 0 {
        return 0;
    }
    match u16_at(data, table + 4).unwrap_or(0) {
        0 => 0,
        offset => u16_at(data, table + offset).unwrap_or(0),
    }
}

fn language_count(data: &[u8], script: usize) -> usize {
    if script == 0 {
        return 0;
    }
    u16_at(data, script + 2).map_or(0, |count| (count + 1) & 0xffff)
}

fn language_at(data: &[u8], script: usize, index: usize) -> Option<(u32, usize)> {
    if script == 0 {
        return None;
    }
    if index == 0 {
        return Some((DFLT, default_language(data, script)?));
    }
    let record = script + 4 + (index - 1) * 6;
    let name = be::u32(data, record)?;
    match u16_at(data, record + 4)? {
        0 => None,
        offset => Some((name, script + offset)),
    }
}

fn language_by_name(data: &[u8], script: usize, name: u32) -> Option<usize> {
    if script == 0 {
        return None;
    }
    let count = u16_at(data, script + 2)?;
    let found = search(count, |index| {
        Some(name.cmp(&be::u32(data, script + 4 + index * 6)?))
    });
    if let Some(index) = found {
        return match u16_at(data, script + 4 + index * 6 + 4)? {
            0 => None,
            offset => Some(script + offset),
        };
    }
    default_language(data, script)
}

fn names(data: &[u8], table: usize, language: usize) -> impl Iterator<Item = u32> + '_ {
    let count = if language == 0 {
        0
    } else {
        u16_at(data, language + 4).unwrap_or(0)
    };
    (0..count).filter_map(move |index| {
        let feature = u16_at(data, language + 6 + index * 2)?;
        if table == 0 {
            return None;
        }
        let records = table + u16_at(data, table + 6)?;
        if records == table {
            return None;
        }
        let record = records + 2 + feature * 6;
        let name = be::u32(data, record)?;
        (u16_at(data, record + 4)? != 0).then_some(name)
    })
}

fn languages(data: &[u8], gsub: usize, gpos: usize, scripts: (usize, usize)) -> bool {
    let (sub, pos) = scripts;
    let ligating = |sub_language: usize, pos_language: usize| {
        names(data, gsub, sub_language)
            .chain(names(data, gpos, pos_language))
            .any(|name| LIGATING.contains(&name))
    };
    for index in 0..language_count(data, sub) {
        let Some((name, offset)) = language_at(data, sub, index) else {
            continue;
        };
        let other = if name == DFLT {
            default_language(data, pos)
        } else {
            language_by_name(data, pos, name)
        };
        if ligating(offset, other.unwrap_or(0)) {
            return true;
        }
    }
    for index in 0..language_count(data, pos) {
        let Some((name, offset)) = language_at(data, pos, index) else {
            continue;
        };
        if language_by_name(data, sub, name).is_none() && ligating(0, offset) {
            return true;
        }
    }
    false
}

pub(crate) fn ligates(data: &[u8], gsub: u32, gpos: u32) -> bool {
    let (gsub, gpos) = (gsub as usize, gpos as usize);
    let wanted = |name: u32| name == DFLT || name == LATN;
    for index in 0..script_count(data, gsub) {
        let Some((name, offset)) = script_at(data, gsub, index) else {
            continue;
        };
        let other = script(data, gpos, name).unwrap_or(0);
        if wanted(name) && languages(data, gsub, gpos, (offset, other)) {
            return true;
        }
    }
    for index in 0..script_count(data, gpos) {
        let Some((name, offset)) = script_at(data, gpos, index) else {
            continue;
        };
        if script(data, gsub, name).is_none()
            && wanted(name)
            && languages(data, gsub, gpos, (0, offset))
        {
            return true;
        }
    }
    false
}
