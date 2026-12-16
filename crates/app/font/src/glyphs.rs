use std::iter;

use super::cluster::Char;

pub(crate) const SUBSTITUTED: u16 = 1;
const LIGATED: u16 = 2;
pub(crate) const COMPONENT: u16 = 4;
const IGNORABLE: u16 = 64;
pub(crate) const DELETED: u16 = 0xffff;

#[derive(Clone, Copy, Default)]
pub(crate) struct Glyph {
    pub(crate) id: u16,
    pub(crate) flags: u16,
    pub(crate) class: u8,
    pub(crate) mark_type: u8,
    pub(crate) skip: bool,
    pub(crate) cluster: u32,
}

#[derive(Default)]
pub(crate) struct Buffer {
    pub(crate) glyphs: Vec<Glyph>,
    ligated: Vec<bool>,
    ranges: Vec<(u32, u32)>,
    shaped: Vec<u16>,
    reversed: bool,
}

impl Buffer {
    pub(crate) fn clear(&mut self) {
        self.glyphs.clear();
        self.ligated.clear();
        self.ranges.clear();
        self.reversed = false;
    }

    pub(crate) fn push(&mut self, chars: &[Char], range: (u32, u32)) {
        let cluster = self.ranges.len() as u32;
        self.glyphs.extend(chars.iter().map(|c| Glyph {
            id: c.glyph,
            flags: u16::from(c.ignorable) << 6,
            cluster,
            ..Glyph::default()
        }));
        self.ligated.push(false);
        self.ranges.push(range);
    }

    pub(crate) fn substitute(&mut self, index: usize, id: u16) {
        let glyph = &mut self.glyphs[index];
        glyph.id = id;
        glyph.flags |= SUBSTITUTED;
    }

    pub(crate) fn ligate(&mut self, index: usize, id: u16, components: &[usize]) {
        if components.is_empty() {
            return;
        }
        let glyph = &mut self.glyphs[index];
        glyph.id = id;
        glyph.flags |= SUBSTITUTED | LIGATED;
        let cluster = glyph.cluster;
        let mut last = index;
        for &component in components {
            let glyph = &mut self.glyphs[component];
            self.ligated[glyph.cluster as usize] = true;
            glyph.id = DELETED;
            glyph.flags |= COMPONENT;
            glyph.class = 5;
            glyph.cluster = cluster;
            glyph.skip = true;
            if component > last + 1 {
                for glyph in &mut self.glyphs[last + 1..component] {
                    if glyph.mark_type != 0 || glyph.class == 3 {
                        glyph.cluster = cluster;
                    }
                }
            }
            last = component;
        }
        for glyph in self.glyphs.iter_mut().skip(last + 1) {
            if glyph.mark_type == 0 && glyph.class != 3 {
                break;
            }
            glyph.cluster = cluster;
        }
    }

    pub(crate) fn replace(&mut self, index: usize, ids: &[u16]) {
        match ids {
            [] => {
                self.glyphs.remove(index);
            }
            &[id] => self.substitute(index, id),
            _ => {
                let glyph = self.glyphs[index];
                self.glyphs.splice(
                    index..=index,
                    ids.iter().map(|&id| Glyph {
                        id,
                        flags: SUBSTITUTED,
                        ..glyph
                    }),
                );
            }
        }
    }

    pub(crate) fn insert(&mut self, index: usize, ids: impl ExactSizeIterator<Item = u16>) {
        if index > self.glyphs.len() {
            return;
        }
        let glyph = self.glyphs.get(index).copied().unwrap_or_default();
        self.glyphs.splice(
            index..index,
            ids.map(|id| Glyph {
                id,
                flags: 0,
                ..glyph
            }),
        );
    }

    pub(crate) fn order(&mut self, reversed: bool) {
        if reversed != self.reversed {
            self.glyphs.reverse();
            self.reversed = reversed;
        }
    }

    pub(crate) fn settle(&mut self, morx: bool) {
        self.glyphs
            .retain(|glyph| glyph.flags & COMPONENT == 0 && !(morx && glyph.id == DELETED));
    }

    pub(crate) fn clusters(&mut self, mut f: impl FnMut((u32, u32), &[u16])) {
        let sentinel = Glyph {
            cluster: self.ranges.len() as u32,
            ..Glyph::default()
        };
        let mut last = 0;
        self.shaped.clear();
        for glyph in self.glyphs.iter().chain(iter::once(&sentinel)) {
            if glyph.cluster != last {
                if last > glyph.cluster || glyph.cluster - last == 1 {
                    f(self.ranges[last as usize], &self.shaped);
                    self.shaped.clear();
                } else {
                    let start = last as usize;
                    let end = glyph.cluster as usize;
                    let mut group = start + 1;
                    while group < end && self.ligated[group] {
                        group += 1;
                    }
                    if !self.shaped.is_empty() {
                        f(
                            (self.ranges[start].0, self.ranges[group - 1].1),
                            &self.shaped,
                        );
                        self.shaped.clear();
                    }
                    for &range in &self.ranges[group..end] {
                        f(range, &[]);
                    }
                }
            }
            last = glyph.cluster;
            if glyph.flags & IGNORABLE == 0 {
                self.shaped.push(glyph.id);
            }
        }
    }
}
