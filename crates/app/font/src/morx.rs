use std::cmp::Ordering;

use super::be;
use super::glyphs::{Buffer, DELETED, Glyph};
use super::gsub::{fits, search};

const MAX_CYCLES: u16 = 16;
const MAX_COMPONENTS: usize = 32;
const DONT_ADVANCE: u16 = 0x4000;
const MARK: u16 = 0x8000;
const LIGATING: [u16; 2] = [258, 8450];
const REARRANGEMENTS: [u8; 16] = [
    0x00, 0x10, 0x01, 0x11, 0x20, 0x30, 0x02, 0x03, 0x12, 0x13, 0x21, 0x31, 0x22, 0x32, 0x23, 0x33,
];

fn lookup(data: &[u8], offset: usize, glyph: u16) -> Option<u16> {
    let records = offset + 12;
    let count = || be::u16(data, offset + 4).map(usize::from);
    match be::u16(data, offset)? {
        0 => be::u16(data, offset + 2 + usize::from(glyph) * 2),
        2 => {
            let found = search(count()?, |index| {
                let record = records + index * 6;
                if glyph > be::u16(data, record)? {
                    return Some(Ordering::Greater);
                }
                Some(if glyph < be::u16(data, record + 2)? {
                    Ordering::Less
                } else {
                    Ordering::Equal
                })
            })?;
            be::u16(data, records + found * 6 + 4)
        }
        4 => {
            let found = search(count()?, |index| {
                let record = records + index * 6;
                let first = be::u16(data, record + 2)?;
                Some(if glyph > be::u16(data, record)? {
                    Ordering::Greater
                } else if glyph < first {
                    Ordering::Less
                } else {
                    Ordering::Equal
                })
            })?;
            let record = records + found * 6;
            let first = be::u16(data, record + 2)?;
            let values = usize::from(be::u16(data, record + 4)?) + offset;
            be::u16(data, values + usize::from(glyph - first) * 2)
        }
        6 => {
            let found = search(count()?, |index| {
                Some(glyph.cmp(&be::u16(data, records + index * 4)?))
            })?;
            be::u16(data, records + found * 4 + 2)
        }
        8 => trimmed(data, offset + 2, glyph),
        10 => trimmed(data, offset + 4, glyph),
        _ => None,
    }
}

fn trimmed(data: &[u8], header: usize, glyph: u16) -> Option<u16> {
    let first = be::u16(data, header)?;
    let count = be::u16(data, header + 2)?;
    let index = glyph.checked_sub(first).filter(|&index| index < count)?;
    be::u16(data, header + 4 + usize::from(index) * 2)
}

#[derive(Clone, Copy)]
struct Entry {
    state: u16,
    flags: u16,
    data: [u16; 2],
}

#[derive(Clone, Copy)]
struct States<'a> {
    data: &'a [u8],
    classes: usize,
    class_table: usize,
    state_array: usize,
    entry_table: usize,
}

impl<'a> States<'a> {
    fn read(data: &'a [u8]) -> Option<States<'a>> {
        Some(States {
            data,
            classes: be::u32(data, 0)? as usize,
            class_table: be::u32(data, 4)? as usize,
            state_array: be::u32(data, 8)? as usize,
            entry_table: be::u32(data, 12)? as usize,
        })
    }

    fn class(&self, glyph: u16) -> u16 {
        if glyph == DELETED {
            return 2;
        }
        lookup(self.data, self.class_table, glyph).unwrap_or(1)
    }

    fn entry(&self, state: u16, class: u16, words: usize) -> Option<Entry> {
        let cell =
            self.state_array + usize::from(state) * self.classes * 2 + usize::from(class) * 2;
        let index = usize::from(be::u16(self.data, cell)?);
        let at = self.entry_table + index * (4 + words * 2);
        if !fits(self.data, at, 4 + words * 2) {
            return None;
        }
        let word = |n: usize| {
            if n < words {
                be::u16(self.data, at + 4 + n * 2).unwrap_or(0)
            } else {
                0
            }
        };
        Some(Entry {
            state: be::u16(self.data, at)?,
            flags: be::u16(self.data, at + 2)?,
            data: [word(0), word(1)],
        })
    }
}

fn advance(cycles: &mut u16, flags: u16) -> bool {
    if flags & DONT_ADVANCE == 0 || *cycles > MAX_CYCLES {
        *cycles = 0;
        return true;
    }
    *cycles += 1;
    false
}

fn rearrange(glyphs: &mut [Glyph], verb: u16, start: usize, last: usize) {
    let map = REARRANGEMENTS[usize::from(verb & 0xf)];
    let left = usize::from((map >> 4).min(2));
    let right = usize::from((map & 0xf).min(2));
    let end = (last + 1).min(glyphs.len());
    if end < start + left + right {
        return;
    }
    let mut saved = [Glyph::default(); 4];
    saved[..left].copy_from_slice(&glyphs[start..start + left]);
    saved[2..2 + right].copy_from_slice(&glyphs[end - right..end]);
    if left != right {
        glyphs.copy_within(start + left..end - right, start + right);
    }
    glyphs[start..start + right].copy_from_slice(&saved[2..2 + right]);
    glyphs[end - left..end].copy_from_slice(&saved[..left]);
    if map >> 4 == 3 {
        glyphs.swap(end - 1, end - 2);
    }
    if map & 0xf == 3 {
        glyphs.swap(start, start + 1);
    }
}

#[derive(Default)]
struct Rearranging {
    state: u16,
    first: usize,
    last: usize,
    cycles: u16,
}

impl Rearranging {
    fn step(
        &mut self,
        states: &States,
        index: usize,
        class: u16,
        glyphs: &mut [Glyph],
    ) -> Option<usize> {
        let entry = states.entry(self.state, class, 0)?;
        self.state = entry.state;
        if entry.flags & MARK != 0 {
            self.first = index;
        }
        if entry.flags & 0x2000 != 0 {
            self.last = index;
        }
        let verb = entry.flags & 0xf;
        if verb != 0 && self.first <= self.last {
            rearrange(glyphs, verb, self.first, self.last);
        }
        Some(usize::from(advance(&mut self.cycles, entry.flags)))
    }
}

#[derive(Default)]
struct Marking {
    state: u16,
    set: bool,
    index: usize,
    id: u16,
}

impl Marking {
    fn step(
        &mut self,
        table: &Contextual,
        index: usize,
        glyph: u16,
        end: bool,
        buffer: &mut Buffer,
    ) -> Option<()> {
        if end && !self.set {
            return Some(());
        }
        let states = &table.states;
        let mut last = glyph;
        let mut current = glyph;
        let mut class = if end { 0 } else { states.class(glyph) };
        if index == 0 && !end {
            self.index = 0;
            self.id = glyph;
        }
        let mut cycles = 0;
        loop {
            let entry = states.entry(self.state, class, 2)?;
            self.state = entry.state;
            let [marked, now] = entry.data;
            if marked != 0xffff
                && let Some(id) = table.substitution(marked, self.id)
            {
                buffer.substitute(self.index, id);
                if self.index == index {
                    last = id;
                    current = id;
                }
            }
            if now != 0xffff
                && let Some(id) = table.substitution(now, last)
            {
                buffer.substitute(index, id);
                current = id;
            }
            if entry.flags & MARK != 0 {
                self.set = true;
                self.index = index;
                self.id = current;
            }
            if entry.flags & DONT_ADVANCE == 0 || cycles > MAX_CYCLES {
                return Some(());
            }
            cycles += 1;
            class = states.class(current);
            last = current;
        }
    }
}

struct Contextual<'a> {
    states: States<'a>,
    table: usize,
}

impl Contextual<'_> {
    fn substitution(&self, index: u16, glyph: u16) -> Option<u16> {
        let data = self.states.data;
        let offset = be::u32(data, self.table + usize::from(index) * 4)? as usize + self.table;
        lookup(data, offset, glyph)
    }
}

struct LigatureTable<'a> {
    states: States<'a>,
    actions: usize,
    components: usize,
    ligatures: usize,
}

struct Components {
    state: u16,
    indices: [usize; MAX_COMPONENTS],
    glyphs: [u16; MAX_COMPONENTS],
    len: usize,
}

impl Components {
    fn new() -> Components {
        Components {
            state: 0,
            indices: [0; MAX_COMPONENTS],
            glyphs: [0; MAX_COMPONENTS],
            len: 0,
        }
    }

    fn step(
        &mut self,
        table: &LigatureTable,
        index: usize,
        glyph: u16,
        end: bool,
        buffer: &mut Buffer,
    ) -> Option<()> {
        let states = &table.states;
        let data = states.data;
        let class = if end { 0 } else { states.class(glyph) };
        let mut cycles = 0;
        loop {
            let entry = states.entry(self.state, class, 1)?;
            self.state = entry.state;
            if entry.flags & MARK != 0 {
                if self.len == MAX_COMPONENTS {
                    return None;
                }
                self.indices[self.len] = index;
                self.glyphs[self.len] = glyph;
                self.len += 1;
            }
            if entry.flags & 0x2000 != 0 {
                let mut action_index = entry.data[0];
                let mut ligature = 0u32;
                let stop = self.len;
                let mut position = stop;
                while position > 0 {
                    position -= 1;
                    let action = be::u32(data, table.actions + usize::from(action_index) * 4)?;
                    action_index = action_index.wrapping_add(1);
                    let mut offset = action & 0x3fff_ffff;
                    if offset & 0x2000_0000 != 0 {
                        offset |= 0xc000_0000;
                    }
                    let component =
                        i32::from(self.glyphs[position]).wrapping_add(offset as i32) as u32;
                    let component = be::u16(data, table.components + component as usize * 2)?;
                    ligature = ligature.wrapping_add(u32::from(component));
                    if action & 0xc000_0000 != 0 {
                        let id = be::u16(data, table.ligatures + ligature as usize * 2)?;
                        buffer.ligate(
                            self.indices[position],
                            id,
                            &self.indices[position + 1..stop],
                        );
                        self.glyphs[position] = id;
                        position += 1;
                    }
                    if action & 0x8000_0000 != 0 || cycles > MAX_CYCLES * 2 {
                        break;
                    }
                    cycles += 1;
                }
                self.len = position;
            }
            if entry.flags & DONT_ADVANCE == 0 || cycles > MAX_CYCLES {
                return Some(());
            }
            cycles += 1;
        }
    }
}

#[derive(Default)]
struct Inserting {
    state: u16,
    mark: usize,
    cycles: u16,
}

impl Inserting {
    fn step(
        &mut self,
        states: &States,
        actions: usize,
        index: usize,
        class: u16,
        buffer: &mut Buffer,
    ) -> Option<usize> {
        let data = states.data;
        let entry = states.entry(self.state, class, 2)?;
        self.state = entry.state;
        let [current, marked] = entry.data;
        let insert = |buffer: &mut Buffer, at: usize, action: u16, len: usize| {
            let from = actions + usize::from(action) * 2;
            if !fits(data, from, len * 2) {
                return None;
            }
            buffer.insert(
                at,
                (0..len).map(|n| be::u16(data, from + n * 2).unwrap_or(0)),
            );
            Some(len)
        };
        let mut working = index;
        let mut inserted = 0;
        if marked != 0xffff {
            let at = if entry.flags & 0x400 != 0 {
                self.mark
            } else {
                self.mark + 1
            };
            inserted = insert(buffer, at, marked, usize::from(entry.flags & 0x1f))?;
            working += inserted;
        }
        if entry.flags & MARK != 0 {
            self.mark = index;
        }
        let mut added = 0;
        if current != 0xffff {
            let at = if entry.flags & 0x800 != 0 {
                working
            } else {
                working + 1
            };
            added = insert(buffer, at, current, usize::from(entry.flags & 0x3e0) >> 5)?;
        }
        Some(if advance(&mut self.cycles, entry.flags) {
            inserted + added + 1
        } else {
            inserted
        })
    }
}

struct Chain {
    offset: usize,
    flags: u32,
    features: usize,
    subtables: u32,
}

struct Chains<'a> {
    data: &'a [u8],
    offset: usize,
    left: u32,
}

impl<'a> Chains<'a> {
    fn new(data: &'a [u8], morx: u32) -> Chains<'a> {
        let data = data.get(morx as usize..).unwrap_or_default();
        Chains {
            data,
            offset: 8,
            left: be::u32(data, 4).unwrap_or(0),
        }
    }
}

impl Iterator for Chains<'_> {
    type Item = Chain;

    fn next(&mut self) -> Option<Chain> {
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let offset = self.offset;
        self.offset += be::u32(self.data, offset + 4)? as usize;
        Some(Chain {
            offset,
            flags: be::u32(self.data, offset)?,
            features: be::u32(self.data, offset + 8)? as usize,
            subtables: be::u32(self.data, offset + 12)?,
        })
    }
}

fn subtable(
    data: &[u8],
    kind: u32,
    buffer: &mut Buffer,
    ops: &mut usize,
    budget: usize,
) -> Option<()> {
    match kind {
        0 => {
            let states = States::read(data)?;
            let mut state = Rearranging::default();
            let mut index = 0;
            while index < buffer.glyphs.len() && *ops < budget {
                let class = states.class(buffer.glyphs[index].id);
                match state.step(&states, index, class, &mut buffer.glyphs) {
                    Some(advance) => index += advance,
                    None => break,
                }
                *ops += 1;
            }
            state.step(&states, index, 0, &mut buffer.glyphs);
        }
        1 => {
            let table = Contextual {
                table: be::u32(data, 16)? as usize,
                states: States::read(data)?,
            };
            let mut state = Marking::default();
            for index in 0..buffer.glyphs.len() {
                let glyph = buffer.glyphs[index].id;
                state.step(&table, index, glyph, false, buffer);
            }
            if let Some(last) = buffer.glyphs.last().map(|glyph| glyph.id) {
                state.step(&table, buffer.glyphs.len() - 1, last, true, buffer);
            }
        }
        2 => {
            let table = LigatureTable {
                states: States::read(data)?,
                actions: be::u32(data, 16)? as usize,
                components: be::u32(data, 20)? as usize,
                ligatures: be::u32(data, 24)? as usize,
            };
            let mut state = Components::new();
            let mut index = 0;
            while index < buffer.glyphs.len() && *ops < budget {
                let glyph = buffer.glyphs[index].id;
                if state.step(&table, index, glyph, false, buffer).is_none() {
                    break;
                }
                index += 1;
                *ops += 1;
            }
            let last = buffer.glyphs.len().saturating_sub(1);
            state.step(&table, last, 0, true, buffer);
        }
        4 => {
            for glyph in &mut buffer.glyphs {
                if let Some(id) = lookup(data, 0, glyph.id) {
                    glyph.id = id;
                }
            }
        }
        5 => {
            let states = States::read(data)?;
            let actions = be::u32(data, 16)? as usize;
            let mut state = Inserting::default();
            let mut index = 0;
            while index < buffer.glyphs.len() && *ops < budget {
                let class = states.class(buffer.glyphs[index].id);
                match state.step(&states, actions, index, class, buffer) {
                    Some(advance) => index += advance,
                    None => break,
                }
                *ops += 1;
            }
            let last = buffer.glyphs.len().saturating_sub(1);
            state.step(&states, actions, last, 0, buffer);
        }
        _ => {}
    }
    Some(())
}

pub(crate) fn apply(data: &[u8], morx: u32, buffer: &mut Buffer) {
    let budget = buffer.glyphs.len() * 16;
    let chains = Chains::new(data, morx);
    let table = chains.data;
    for chain in chains {
        let mut ops = 0;
        let mut offset = chain.offset + 16 + 12 * chain.features;
        for _ in 0..chain.subtables {
            let at = offset;
            let Some(length) = be::u32(table, at) else {
                break;
            };
            offset += length as usize;
            let (Some(coverage), Some(flags)) = (be::u32(table, at + 4), be::u32(table, at + 8))
            else {
                break;
            };
            if flags & chain.flags == 0 {
                continue;
            }
            buffer.order((coverage >> 28) & 0b100 != 0);
            if let Some(data) = table.get(at + 12..) {
                subtable(data, coverage & 0xff, buffer, &mut ops, budget);
            }
        }
    }
    buffer.order(false);
}

pub(crate) fn ligates(data: &[u8], morx: u32) -> bool {
    let chains = Chains::new(data, morx);
    let table = chains.data;
    for chain in chains {
        for index in 0..chain.features {
            let at = chain.offset + 16 + index * 12;
            if be::u32(table, at + 8).is_none() {
                break;
            }
            let feature = be::u16(table, at).unwrap_or(0);
            let setting = be::u16(table, at + 2).unwrap_or(0);
            if LIGATING.contains(&((feature << 8) | setting)) {
                return true;
            }
        }
    }
    false
}
