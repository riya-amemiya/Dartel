use dartel_color::Color;

use super::cell::Cell;
use super::links::Kept;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StyleId(u32);

impl StyleId {
    pub const DEFAULT: StyleId = StyleId(0);

    #[inline]
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    #[inline]
    pub(super) const fn raw(self) -> u32 {
        self.0
    }

    #[inline]
    pub(super) const fn from_raw(raw: u32) -> StyleId {
        StyleId(raw)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs(u16);

impl Attrs {
    pub const BOLD: Attrs = Attrs(1);
    pub const DIM: Attrs = Attrs(1 << 1);
    pub const ITALIC: Attrs = Attrs(1 << 2);
    pub const UNDERLINE: Attrs = Attrs(1 << 3);
    pub const DOUBLE_UNDERLINE: Attrs = Attrs(1 << 4);
    pub const CURLY_UNDERLINE: Attrs = Attrs(1 << 5);
    pub const DOTTED_UNDERLINE: Attrs = Attrs(1 << 6);
    pub const DASHED_UNDERLINE: Attrs = Attrs(1 << 7);
    pub const BLINK: Attrs = Attrs(1 << 8);
    pub const INVERSE: Attrs = Attrs(1 << 9);
    pub const HIDDEN: Attrs = Attrs(1 << 10);
    pub const STRIKETHROUGH: Attrs = Attrs(1 << 11);
    pub const ANY_UNDERLINE: Attrs = Attrs(0b1111_1000);

    #[inline]
    #[must_use]
    pub const fn contains(self, other: Attrs) -> bool {
        self.0 & other.0 != 0
    }

    #[inline]
    pub fn set(&mut self, other: Attrs, yes: bool) {
        if yes {
            self.0 |= other.0;
        } else {
            self.0 &= !other.0;
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub foreground: Color,
    pub background: Color,
    pub underline: Color,
    pub attrs: Attrs,
    pub link: u16,
}

impl Style {
    #[inline]
    fn key(self) -> u128 {
        u128::from(self.foreground.bits())
            | u128::from(self.background.bits()) << 32
            | u128::from(self.underline.bits()) << 64
            | u128::from(self.attrs.0) << 96
            | u128::from(self.link) << 112
    }
}

const RECENT: usize = 16;
const MIN_SLOTS: usize = 64;
const MIN_LIMIT: usize = 1 << 16;
const MAX_LIMIT: usize = 1 << 29;
const CELLS_PER_STYLE: usize = 16;
const EMPTY: u32 = 0;
const UNSEEN: StyleId = StyleId(u32::MAX);

#[inline]
fn spread(key: u128) -> usize {
    let low = key as u64 ^ 0x9E37_79B9_7F4A_7C15;
    let high = (key >> 64) as u64 ^ 0xD1B5_4A32_D192_ED03;
    let product = u128::from(low) * u128::from(high);
    (product ^ product >> 64) as usize
}

#[derive(Clone, Debug)]
pub(super) struct StyleTable {
    styles: Vec<Style>,
    slots: Vec<u32>,
    recent: [(u128, StyleId); RECENT],
    limit: usize,
}

impl StyleTable {
    pub(super) fn new() -> StyleTable {
        StyleTable::with(vec![Style::default()], MIN_SLOTS, MIN_LIMIT)
    }

    fn with(styles: Vec<Style>, slots: usize, limit: usize) -> StyleTable {
        let mut table = StyleTable {
            styles,
            slots: Vec::new(),
            recent: [(Style::default().key(), StyleId::DEFAULT); RECENT],
            limit,
        };
        table.index(slots);
        table
    }

    fn index(&mut self, slots: usize) {
        self.slots = vec![EMPTY; slots];
        let mask = slots - 1;
        for (id, style) in self.styles.iter().enumerate().skip(1) {
            let mut slot = spread(style.key()) & mask;
            while self.slots[slot] != EMPTY && self.styles[self.slots[slot] as usize] != *style {
                slot = (slot + 1) & mask;
            }
            self.slots[slot] = id as u32;
        }
    }

    #[inline]
    pub(super) fn get(&self, id: StyleId) -> Style {
        self.styles[id.index()]
    }

    pub(super) fn intern(&mut self, style: Style) -> Option<StyleId> {
        let key = style.key();
        let recent = (key ^ key >> 29 ^ key >> 61 ^ key >> 93) as usize % RECENT;
        if self.recent[recent].0 == key {
            return Some(self.recent[recent].1);
        }
        let id = self.find(style, key)?;
        self.recent[recent] = (key, id);
        Some(id)
    }

    fn find(&mut self, style: Style, key: u128) -> Option<StyleId> {
        if style == Style::default() {
            return Some(StyleId::DEFAULT);
        }
        let mask = self.slots.len() - 1;
        let mut slot = spread(key) & mask;
        while self.slots[slot] != EMPTY {
            if self.styles[self.slots[slot] as usize] == style {
                return Some(StyleId(self.slots[slot]));
            }
            slot = (slot + 1) & mask;
        }
        if self.styles.len() >= self.limit {
            return None;
        }
        let id = self.styles.len() as u32;
        self.styles.push(style);
        self.slots[slot] = id;
        if self.styles.len() * 2 > self.slots.len() {
            self.index(self.slots.len() * 2);
        }
        Some(StyleId(id))
    }

    pub(super) fn unlink(&mut self, kept: &Kept) {
        for style in &mut self.styles {
            if !kept.contains(style.link) {
                style.link = 0;
            }
        }
        self.index(self.slots.len());
        self.recent = [(Style::default().key(), StyleId::DEFAULT); RECENT];
    }
}

pub(super) struct Reclaim {
    old: Vec<Style>,
    kept: Vec<Style>,
    ids: Vec<StyleId>,
    cells: usize,
}

impl Reclaim {
    pub(super) fn new(table: &mut StyleTable) -> Reclaim {
        let old = std::mem::take(&mut table.styles);
        let mut ids = vec![UNSEEN; old.len()];
        ids[0] = StyleId::DEFAULT;
        Reclaim {
            old,
            kept: vec![Style::default()],
            ids,
            cells: 0,
        }
    }

    #[inline]
    pub(super) fn keep(&mut self, id: StyleId) -> StyleId {
        let index = id.index();
        if self.ids[index] == UNSEEN {
            self.ids[index] = StyleId(self.kept.len() as u32);
            self.kept.push(self.old[index]);
        }
        self.ids[index]
    }

    pub(super) fn visit(&mut self, cells: &mut [Cell]) {
        self.cells += cells.len();
        for cell in cells {
            cell.set_style(self.keep(cell.style()));
        }
    }

    pub(super) fn finish(self) -> StyleTable {
        let limit = (self.kept.len() * 2)
            .max(self.cells / CELLS_PER_STYLE)
            .clamp(MIN_LIMIT, MAX_LIMIT);
        StyleTable::with(self.kept, (limit * 2).next_power_of_two(), limit)
    }
}

#[cfg(test)]
mod tests {
    use dartel_color::{Color, Rgb};

    use super::{Style, spread};

    fn slots(style: impl Fn(u16) -> Style) -> usize {
        let mut taken = vec![false; 1 << 17];
        for value in 0..=u16::MAX {
            taken[spread(style(value).key()) % (1 << 17)] = true;
        }
        taken.iter().filter(|&&slot| slot).count()
    }

    fn color(value: u16) -> Color {
        let [red, green] = value.to_be_bytes();
        Color::rgb(Rgb::new(red, green, 0))
    }

    #[test]
    fn styles_that_differ_in_one_field_start_at_different_slots() {
        let plain = Style::default();
        for count in [
            slots(|link| Style { link, ..plain }),
            slots(|value| Style {
                foreground: color(value),
                ..plain
            }),
            slots(|value| Style {
                background: color(value),
                ..plain
            }),
            slots(|value| Style {
                underline: color(value),
                ..plain
            }),
        ] {
            assert!(count > 40_000, "{count}");
        }
    }
}
