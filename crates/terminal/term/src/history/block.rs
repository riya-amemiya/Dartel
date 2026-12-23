use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

use super::line::Kept;
use crate::cell::Cell;
use crate::find::push_cells;
use crate::placeholder::PLACEHOLDER;
use crate::row::{Extras, WRAPPED};
use crate::style::{Reclaim, StyleId};

pub(super) const ROWS: usize = 256;

pub(super) const BLANK: u32 = 1 << 30;
const STYLE: u32 = (1 << 29) - 1;
pub(super) const TAIL: u8 = 1 << 6;
const LONGEST: usize = u8::MAX as usize;
const GROUP: usize = 8;
const WIDE_BYTES: usize = GROUP / 2 * 3;
const ROOM: usize = 4;
pub(super) const WORD: usize = 32;

#[derive(Clone, Copy, Debug)]
pub(super) struct Entry {
    pub(super) end: u32,
    parts: u32,
    pub(super) epoch: u32,
    pub(super) occupied: u16,
    tags: u8,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Look {
    pub(super) entries: Vec<Entry>,
    pub(super) lengths: Vec<u8>,
    pub(super) ids: Vec<u32>,
    pub(super) extras: VecDeque<(u16, Box<Extras>)>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub(super) style: StyleId,
    pub(super) count: usize,
    pub(super) blank: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Open {
    text: Vec<u8>,
    end: usize,
    pub(super) look: Look,
}

#[derive(Clone, Debug)]
pub(super) struct Block {
    pub(super) first: usize,
    pub(super) text: Arc<[u8]>,
    pub(super) look: Look,
    widest: u16,
}

impl Run {
    pub(super) fn id(self) -> u32 {
        self.style.raw() | if self.blank { BLANK } else { 0 }
    }
}

impl Entry {
    pub(super) fn flags(self) -> u8 {
        self.tags & !TAIL
    }

    pub(super) fn tag(&mut self, tags: u8) {
        self.tags |= tags;
    }

    pub(super) fn untag(&mut self, tags: u8) {
        self.tags &= !tags;
    }

    pub(super) fn width(self) -> u16 {
        if self.tags & (TAIL | WRAPPED) == 0 {
            self.occupied
        } else {
            u16::MAX
        }
    }
}

impl Look {
    pub(super) fn start(&self, row: usize) -> usize {
        row.checked_sub(1)
            .map_or(0, |above| self.entries[above].end as usize)
    }

    pub(super) fn span(&self, row: usize) -> Range<usize> {
        self.start(row)..self.entries[row].end as usize
    }

    fn first_part(&self, row: usize) -> usize {
        row.checked_sub(1)
            .map_or(0, |above| self.entries[above].parts as usize)
    }

    fn parts(&self, row: usize) -> Range<usize> {
        self.first_part(row)..self.entries[row].parts as usize
    }

    pub(super) fn is_plain(&self, row: usize) -> bool {
        self.parts(row).is_empty()
    }

    pub(super) fn spacers(&self, row: usize) -> &[u32] {
        let range = self.parts(row);
        let words = self.lengths[range.clone()]
            .iter()
            .take_while(|&&length| length == 0)
            .count();
        &self.ids[range][..words]
    }

    pub(super) fn runs(&self, row: usize) -> impl Iterator<Item = Run> {
        let range = self.first_part(row) + self.spacers(row).len()..self.parts(row).end;
        let plain = range.is_empty().then(|| Run {
            style: StyleId::DEFAULT,
            count: usize::from(self.entries[row].occupied),
            blank: false,
        });
        self.lengths[range.clone()]
            .iter()
            .zip(&self.ids[range])
            .map(|(&count, &id)| Run {
                style: StyleId::from_raw(id & STYLE),
                count: usize::from(count),
                blank: id & BLANK != 0,
            })
            .chain(plain)
    }

    pub(super) fn styles(&self, skip: usize) -> impl DoubleEndedIterator<Item = StyleId> {
        let first = self.first_part(skip);
        self.lengths[first..]
            .iter()
            .zip(&self.ids[first..])
            .filter(|&(&length, _)| length > 0)
            .map(|(_, &id)| StyleId::from_raw(id & STYLE))
    }

    pub(super) fn restyle(&mut self, skip: usize, reclaim: &mut Reclaim) {
        let first = self.first_part(skip);
        for (length, id) in self.lengths[first..].iter().zip(&mut self.ids[first..]) {
            if *length > 0 {
                *id = *id & !STYLE | reclaim.visit(StyleId::from_raw(*id & STYLE)).raw();
            }
        }
    }

    pub(super) fn extras(&self, row: usize) -> Option<&Extras> {
        if self.extras.is_empty() {
            return None;
        }
        self.extras
            .binary_search_by_key(&(row as u16), |(at, _)| *at)
            .ok()
            .map(|index| &*self.extras[index].1)
    }

    pub(super) fn run(&mut self, id: u32, mut count: usize) {
        while count > 0 {
            let length = count.min(LONGEST);
            self.lengths.push(length as u8);
            self.ids.push(id);
            count -= length;
        }
    }

    fn keep(&mut self, extras: Option<Box<Extras>>) {
        if let Some(extras) = extras.filter(|extras| !extras.is_empty()) {
            self.extras.push_back((self.entries.len() as u16, extras));
        }
    }

    fn take(&mut self) -> Look {
        let look = Look {
            entries: self.entries.clone(),
            lengths: self.lengths.clone(),
            ids: self.ids.clone(),
            extras: std::mem::take(&mut self.extras),
        };
        self.clear();
        look
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.lengths.clear();
        self.ids.clear();
        self.extras.clear();
    }

    fn replica(&self) -> Look {
        Look {
            entries: self
                .entries
                .iter()
                .map(|&entry| Entry {
                    tags: entry.tags & (TAIL | WRAPPED),
                    ..entry
                })
                .collect(),
            lengths: self.lengths.clone(),
            ids: self
                .lengths
                .iter()
                .zip(&self.ids)
                .map(|(&length, &id)| if length > 0 { id & !STYLE } else { id })
                .collect(),
            extras: self
                .extras
                .iter()
                .filter(|(_, extras)| !extras.marks.is_empty())
                .map(|(row, extras)| {
                    let marks = extras.marks.clone();
                    (
                        *row,
                        Box::new(Extras {
                            marks,
                            ..Extras::default()
                        }),
                    )
                })
                .collect(),
        }
    }
}

fn settle_marks(extras: &mut Extras, cells: &[Cell]) {
    extras.marks.retain(|&(column, _)| {
        cells
            .get(usize::from(column))
            .is_some_and(|cell| cell.is_marked() || cell.ch() == Some(PLACEHOLDER))
    });
    if !extras.marks.is_sorted_by_key(|&(column, _)| column) {
        extras.marks.sort_by_key(|&(column, _)| column);
    }
}

fn trimmed(cells: &[Cell]) -> &[Cell] {
    let extent = cells
        .iter()
        .rposition(|&cell| cell != Cell::default())
        .map_or(0, |last| last + 1);
    &cells[..extent]
}

fn occupied(cells: &[Cell]) -> usize {
    cells
        .iter()
        .rposition(|cell| !cell.is_blank())
        .map_or(0, |last| last + 1)
}

#[inline]
fn triple(code: u32) -> u32 {
    code >> 12 | (code << 2 & 0x3F00) | (code & 0x3F) << 16 | 0x80_80E0
}

#[inline]
fn encode(code: u32) -> (u32, usize) {
    let low = |shift: u32| code >> shift & 0x3F | 0x80;
    if code < 0x80 {
        (code, 1)
    } else if code < 0x800 {
        (code >> 6 | 0xC0 | low(0) << 8, 2)
    } else if code < 0x1_0000 {
        (triple(code), 3)
    } else {
        (
            code >> 18 | 0xF0 | low(12) << 8 | low(6) << 16 | low(0) << 24,
            4,
        )
    }
}

#[inline]
fn gather(cells: &[Cell], look: Cell) -> (u64, u64) {
    cells
        .iter()
        .enumerate()
        .fold((0, 0), |(bytes, all), (slot, cell)| {
            let bits = cell.apart(look);
            (bytes | bits << (8 * slot), all | bits)
        })
}

#[inline(never)]
fn write_wide(text: &mut [u8], cells: &[Cell], look: Cell) -> usize {
    let spacer = Cell::spacer(look.style());
    let (slots, _) = text.as_chunks_mut::<WIDE_BYTES>();
    let (groups, _) = cells.as_chunks::<GROUP>();
    slots
        .iter_mut()
        .zip(groups)
        .map(|(slot, group)| {
            let [a, b, c, d, e, f, g, h] = *group;
            let wide = [a, c, e, g].map(|cell| cell.apart_wide(look));
            let [a, c, e, g] = wide.map(|code| triple(code as u32));
            let low = u64::from(a) | u64::from(c) << 24 | u64::from(e) << 48;
            slot[..GROUP].copy_from_slice(&low.to_le_bytes());
            slot[GROUP..].copy_from_slice(&(e >> 16 | g << 8).to_le_bytes());
            let all = wide.iter().fold(0, |all, code| all | code);
            let long = wide.iter().fold(!0, |long, code| long & (code + 0xF800));
            all < 0x1_0000
                && long & 0x1_0000 != 0
                && [b, d, f, h]
                    .iter()
                    .fold(0, |rest, cell| rest | cell.apart(spacer))
                    == 0
        })
        .take_while(|&fits| fits)
        .count()
}

#[cold]
#[inline(never)]
fn gather_rest(rest: &[Cell]) -> (u64, u64) {
    gather(rest, Cell::default())
}

#[inline]
fn is_text((bytes, all): (u64, u64), count: usize) -> bool {
    let highs = 0x8080_8080_8080_8080 >> (8 * (GROUP - count));
    all < 0x80 && (bytes + 0x7F7F_7F7F_7F7F_7F7F) & highs == highs
}

impl Open {
    pub(super) fn rows(&self) -> usize {
        self.look.entries.len()
    }

    #[inline]
    pub(super) fn is_full(&self) -> bool {
        self.rows() >= ROWS && (self.rows() >= 2 * ROWS || self.text[..self.end].ends_with(b"\n"))
    }

    pub(super) fn text(&self) -> &[u8] {
        &self.text[..self.end]
    }

    pub(super) fn clear(&mut self) {
        self.end = 0;
        self.look.clear();
    }

    #[inline]
    fn room(&mut self, count: usize) {
        if self.text.len() < self.end + count {
            self.grow(count);
        }
    }

    #[cold]
    fn grow(&mut self, count: usize) {
        let length = (self.end + count).max(self.text.len() * 2);
        self.text.resize(length, 0);
    }

    #[inline]
    pub(super) fn push_bytes(&mut self, bytes: &[u8]) {
        self.room(bytes.len());
        self.text[self.end..self.end + bytes.len()].copy_from_slice(bytes);
        self.end += bytes.len();
    }

    #[inline]
    pub(super) fn close(&mut self, occupied: usize, epoch: u32, tags: u8) {
        self.look.entries.push(Entry {
            end: self.end as u32,
            parts: self.look.ids.len() as u32,
            epoch,
            occupied: occupied as u16,
            tags,
        });
    }

    #[inline]
    pub(super) fn push_plain(&mut self, cells: &[Cell], used: usize, epoch: u32, tags: u8) -> bool {
        let extent = trimmed(&cells[..used]).len();
        self.room(extent + 2 * GROUP);
        let (whole, tail) = (extent / GROUP * GROUP, extent % GROUP);
        if whole > 0 && !self.write_groups(&cells[..whole]) {
            return false;
        }
        let (last, all) = match cells[whole..].first_chunk::<GROUP>() {
            Some(group) => gather(group, Cell::default()),
            None => gather_rest(&cells[whole..]),
        };
        if tail > 0 && !is_text((last, all), tail) {
            return false;
        }
        let at = self.end + whole;
        self.text[at..at + GROUP]
            .copy_from_slice(&(last | u64::from(b'\n') << (8 * tail)).to_le_bytes());
        self.end += extent + usize::from(tags & WRAPPED == 0);
        self.close(extent, epoch, tags);
        true
    }

    fn write_groups(&mut self, cells: &[Cell]) -> bool {
        let (slots, _) = self.text[self.end..].as_chunks_mut::<GROUP>();
        let (groups, _) = cells.as_chunks::<GROUP>();
        slots.iter_mut().zip(groups).all(|(slot, group)| {
            let found = gather(group, Cell::default());
            *slot = found.0.to_le_bytes();
            is_text(found, GROUP)
        })
    }

    pub(super) fn append(
        &mut self,
        cells: &[Cell],
        wide: bool,
        mut extras: Option<Box<Extras>>,
        epoch: u32,
        tags: u8,
    ) {
        let cells = trimmed(cells);
        let occupied = occupied(cells);
        if let Some(extras) = &mut extras {
            settle_marks(extras, cells);
        }
        self.room(cells.len() * ROOM + ROOM);
        let start = self.end;
        self.push_runs(cells, wide);
        self.end -= cells.len() - occupied;
        if let Some(extras) = extras.as_deref().filter(|extras| !extras.marks.is_empty()) {
            let mut text = Vec::new();
            push_cells(&mut text, cells, &extras.marks, 0..occupied);
            self.end = start;
            self.push_bytes(&text);
        }
        self.look.keep(extras);
        if tags & WRAPPED == 0 {
            self.push_bytes(b"\n");
        }
        self.close(
            occupied,
            epoch,
            if occupied < cells.len() {
                tags | TAIL
            } else {
                tags & !TAIL
            },
        );
    }

    fn push_runs(&mut self, cells: &[Cell], wide: bool) {
        let words = self.look.ids.len();
        if wide {
            let words = words + cells.len().div_ceil(WORD);
            self.look.ids.resize(words, 0);
            self.look.lengths.resize(words, 0);
        }
        let first = self.look.ids.len();
        let mut plain = 0;
        let mut column = 0;
        while let Some(&cell) = cells.get(column) {
            let start = column;
            let style = cell.style();
            let id = if cell.is_blank() {
                column += cells[start..]
                    .iter()
                    .take_while(|&&next| next == cell)
                    .count();
                self.text[self.end..self.end + column - start].fill(b' ');
                self.end += column - start;
                style.raw() | BLANK
            } else {
                column = self.push_run(cells, start, words);
                style.raw()
            };
            plain |= id;
            self.look.run(id, column - start);
        }
        if plain == 0 {
            self.look.ids.truncate(first);
            self.look.lengths.truncate(first);
        }
    }

    fn push_run(&mut self, cells: &[Cell], mut column: usize, words: usize) -> usize {
        let text = &mut self.text[self.end..];
        let spacers = &mut self.look.ids[words..];
        let look = Cell::blank(cells[column].style());
        let spacer = Cell::spacer(look.style());
        let mut at = 0;
        while let Some(&cell) = cells.get(column) {
            if cell.is_plain(look) {
                while let Some(group) = cells[column..].first_chunk::<GROUP>()
                    && group[GROUP - 1].is_plain(look)
                    && let found = gather(group, look)
                    && is_text(found, GROUP)
                {
                    text[at..at + GROUP].copy_from_slice(&found.0.to_le_bytes());
                    at += GROUP;
                    column += GROUP;
                }
                while let Some(cell) = cells.get(column)
                    && cell.is_plain(look)
                {
                    text[at] = cell.code() as u8;
                    at += 1;
                    column += 1;
                }
                continue;
            }
            let start = column;
            while let Some([cell, next]) = cells.get(column..).and_then(<[Cell]>::first_chunk::<2>)
                && cell.is_wide_triple(look)
                && *next == spacer
            {
                let groups = write_wide(&mut text[at..], &cells[column..], look);
                if groups > 0 {
                    for start in (column..column + groups * GROUP).step_by(GROUP) {
                        let bits = 0xAA_u64 << (start % WORD);
                        spacers[start / WORD] |= bits as u32;
                        if let Some(next) = spacers.get_mut(start / WORD + 1) {
                            *next |= (bits >> WORD) as u32;
                        }
                    }
                    at += groups * WIDE_BYTES;
                    column += groups * GROUP;
                    continue;
                }
                text[at..at + ROOM].copy_from_slice(&triple(cell.code()).to_le_bytes());
                at += 3;
                column += 1;
                spacers[column / WORD] |= 1 << (column % WORD);
                column += 1;
            }
            while let Some(cell) = cells.get(column)
                && cell.is_triple(look)
            {
                text[at..at + ROOM].copy_from_slice(&triple(cell.code()).to_le_bytes());
                at += 3;
                column += 1;
            }
            if column > start {
                continue;
            }
            if cell.style() != look.style() || cell.is_blank() {
                break;
            }
            if cell.is_spacer() {
                spacers[column / WORD] |= 1 << (column % WORD);
            } else {
                let (bytes, length) = encode(cell.code());
                text[at..at + ROOM].copy_from_slice(&bytes.to_le_bytes());
                at += length;
            }
            column += 1;
        }
        self.end += at;
        column
    }

    pub(super) fn copy(&mut self, line: Kept<'_>) {
        let entry = line.look.entries[line.row];
        let parts = line.look.parts(line.row);
        self.push_bytes(&line.text[line.look.span(line.row)]);
        self.look
            .lengths
            .extend_from_slice(&line.look.lengths[parts.clone()]);
        self.look.ids.extend_from_slice(&line.look.ids[parts]);
        self.look
            .keep(line.look.extras(line.row).cloned().map(Box::new));
        self.close(usize::from(entry.occupied), entry.epoch, entry.tags);
    }

    pub(super) fn line(&self, row: usize) -> Kept<'_> {
        Kept {
            text: &self.text,
            look: &self.look,
            row,
        }
    }

    pub(super) fn split_off(&mut self, row: usize) -> Open {
        let mut later = Open::default();
        for row in row..self.rows() {
            later.copy(self.line(row));
        }
        self.end = self.look.start(row);
        let parts = self.look.first_part(row);
        self.look.lengths.truncate(parts);
        self.look.ids.truncate(parts);
        self.look.entries.truncate(row);
        self.look.extras.retain(|(at, _)| usize::from(*at) < row);
        later
    }

    pub(super) fn replica(&self) -> Open {
        Open {
            text: self.text[..self.end].to_vec(),
            end: self.end,
            look: self.look.replica(),
        }
    }

    pub(super) fn seal(&mut self, first: usize) -> Block {
        let block = Block {
            first,
            text: Arc::from(&self.text[..self.end]),
            widest: self
                .look
                .entries
                .iter()
                .map(|entry| entry.width())
                .max()
                .unwrap_or(0),
            look: self.look.take(),
        };
        self.end = 0;
        block
    }
}

impl Block {
    pub(super) fn rows(&self) -> usize {
        self.look.entries.len()
    }

    pub(super) fn end(&self) -> usize {
        self.first + self.rows()
    }

    pub(super) fn fits(&self, cols: usize) -> bool {
        usize::from(self.widest) <= cols
    }

    pub(super) fn line(&self, row: usize) -> Kept<'_> {
        Kept {
            text: &self.text,
            look: &self.look,
            row,
        }
    }

    pub(super) fn replica(&self) -> Block {
        Block {
            first: self.first,
            text: Arc::clone(&self.text),
            look: self.look.replica(),
            widest: self.widest,
        }
    }

    pub(super) fn reopen(self) -> Open {
        Open {
            text: self.text.to_vec(),
            end: self.text.len(),
            look: self.look,
        }
    }
}
