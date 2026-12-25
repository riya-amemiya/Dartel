mod block;
mod line;
mod strip;

use std::collections::VecDeque;
use std::mem;
use std::ops::Range;
use std::sync::Arc;

pub use line::Line;

use block::{Block, Look, Open, ROWS};
use line::Kept;
use strip::Strip;

use super::cell::Cell;
use super::graphics::Tile;
use super::row::{Extras, Logical, Row, WRAPPED};
use super::style::{Reclaim, StyleId};

#[derive(Clone, Debug, Default)]
pub(super) struct History {
    blocks: VecDeque<Block>,
    open: Open,
    front: usize,
    turn: usize,
    counted: usize,
    lost: u32,
    len: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sealed<'a> {
    pub(super) index: usize,
    pub(super) skipped: usize,
    pub(super) text: &'a Arc<[u8]>,
    look: &'a Look,
}

impl<'a> Sealed<'a> {
    pub(super) fn ends(&self) -> impl Iterator<Item = u32> + use<'a> {
        self.look.entries.iter().map(|entry| entry.end)
    }
}

impl History {
    #[inline]
    pub(super) fn len(&self) -> usize {
        self.len
    }

    fn end(&self) -> usize {
        self.front + self.len
    }

    #[inline]
    pub(super) fn push(&mut self, row: &mut Row, limit: usize) {
        if self.open.is_full() {
            self.seal();
        }
        if !row.is_simple()
            || !self
                .open
                .push_plain(row.cells(), row.used(), row.epoch(), row.flags())
        {
            self.push_styled(row);
        }
        if self.len < limit {
            self.len += 1;
        } else {
            self.drop_first();
        }
    }

    fn push_styled(&mut self, row: &mut Row) {
        let extras = row.take_extras();
        if extras.is_some() {
            self.turn = 0;
        }
        self.open.append(
            row.written(),
            row.is_wide(),
            extras,
            row.epoch(),
            row.flags(),
        );
    }

    fn append(&mut self, cells: &[Cell], extras: Option<Box<Extras>>, epoch: u32, tags: u8) {
        if self.open.is_full() {
            self.seal();
        }
        let wide = cells.iter().any(|cell| cell.is_spacer());
        self.open.append(cells, wide, extras, epoch, tags);
        self.len += 1;
    }

    #[cold]
    fn seal(&mut self) {
        let first = self.end() - self.open.rows();
        self.blocks.push_back(self.open.seal(first));
        self.turn = 0;
    }

    #[inline]
    fn drop_first(&mut self) {
        self.front += 1;
        if self.front >= self.turn {
            self.lost = self.lost();
            self.counted = self.front;
            self.settle_front();
        }
    }

    #[inline]
    pub(super) fn shed(&mut self) {
        self.len -= 1;
        if self.len == 0 {
            self.turn = 0;
        }
        self.drop_first();
    }

    pub(super) fn lost(&self) -> u32 {
        let first = self.front_block();
        let look = match self.blocks.front() {
            Some(block) => &block.look,
            None => &self.open.look,
        };
        look.entries[self.counted.max(first) - first..self.front - first]
            .iter()
            .map(|entry| entry.epoch)
            .fold(self.lost, u32::max)
    }

    fn front_block(&self) -> usize {
        self.blocks
            .front()
            .map_or(self.end() - self.open.rows(), |block| block.first)
    }

    pub(super) fn drop_front(&mut self, count: usize) {
        self.lost = self.lost();
        self.front += count;
        self.counted = self.front;
        self.len -= count;
        self.settle_front();
    }

    #[cold]
    fn settle_front(&mut self) {
        while self
            .blocks
            .front()
            .is_some_and(|block| block.end() <= self.front)
        {
            self.blocks.pop_front();
        }
        if self.len == 0 {
            *self = History {
                lost: self.lost,
                ..History::default()
            };
            return;
        }
        let first = self.front_block();
        let (extras, end) = match self.blocks.front_mut() {
            Some(block) => (
                &mut block.look.extras,
                block.first + block.look.entries.len(),
            ),
            None => (&mut self.open.look.extras, usize::MAX),
        };
        while extras
            .front()
            .is_some_and(|&(at, _)| first + usize::from(at) < self.front)
        {
            extras.pop_front();
        }
        self.turn = extras
            .front()
            .map_or(end, |&(at, _)| first + usize::from(at) + 1);
    }

    pub(super) fn lead(&self) -> (usize, usize) {
        let row = self.front - self.front_block();
        let look = match self.blocks.front() {
            Some(block) => &block.look,
            None => &self.open.look,
        };
        (row, look.start(row))
    }

    pub(super) fn sealed(&self, from: usize) -> impl Iterator<Item = Sealed<'_>> {
        let from = self.front + from;
        let first = self.blocks.partition_point(|block| block.end() <= from);
        self.blocks.range(first..).map(|block| Sealed {
            index: block.first.saturating_sub(self.front),
            skipped: self.front.saturating_sub(block.first),
            text: &block.text,
            look: &block.look,
        })
    }

    fn place(&self, index: usize) -> (Option<usize>, usize) {
        assert!(index < self.len);
        let number = self.front + index;
        let opened = self.end() - self.open.rows();
        if number >= opened {
            return (None, number - opened);
        }
        let guess = (number - self.blocks[0].first) / ROWS;
        let at = if self
            .blocks
            .get(guess)
            .is_some_and(|block| (block.first..block.end()).contains(&number))
        {
            guess
        } else {
            self.blocks.partition_point(|block| block.end() <= number)
        };
        (Some(at), number - self.blocks[at].first)
    }

    pub(super) fn line(&self, index: usize) -> Kept<'_> {
        match self.place(index) {
            (Some(at), row) => self.blocks[at].line(row),
            (None, row) => self.open.line(row),
        }
    }

    pub(super) fn range(
        &self,
        range: Range<usize>,
    ) -> impl DoubleEndedIterator<Item = (usize, Kept<'_>)> {
        let front = self.front;
        let (from, to) = (front + range.start, front + range.end);
        let clip = move |first: usize, rows: usize| {
            from.saturating_sub(first).min(rows)..to.saturating_sub(first).min(rows)
        };
        let opened = self.end() - self.open.rows();
        let first = self.blocks.partition_point(|block| block.end() <= from);
        let last = self.blocks.partition_point(|block| block.first < to);
        self.blocks
            .range(first..last.max(first))
            .flat_map(move |block| {
                clip(block.first, block.rows())
                    .map(move |row| (block.first + row - front, block.line(row)))
            })
            .chain(
                clip(opened, self.open.rows())
                    .map(move |row| (opened + row - front, self.open.line(row))),
            )
    }

    pub(super) fn lines(&self) -> impl DoubleEndedIterator<Item = Kept<'_>> {
        self.range(0..self.len).map(|(_, line)| line)
    }

    pub(super) fn tag(&mut self, index: usize, tags: u8) {
        let (at, row) = self.place(index);
        match at {
            Some(at) => &mut self.blocks[at].look,
            None => &mut self.open.look,
        }
        .entries[row]
            .tag(tags);
    }

    pub(super) fn untag(&mut self, tags: u8) {
        for look in self
            .blocks
            .iter_mut()
            .map(|block| &mut block.look)
            .chain([&mut self.open.look])
        {
            for entry in &mut look.entries {
                entry.untag(tags);
            }
        }
    }

    fn skip(&self, at: usize) -> usize {
        if at == 0 {
            self.front - self.front_block()
        } else {
            0
        }
    }

    pub(super) fn styles_from_last(&self) -> impl Iterator<Item = StyleId> {
        self.open
            .look
            .styles(self.skip(self.blocks.len()))
            .rev()
            .chain(
                self.blocks
                    .iter()
                    .enumerate()
                    .rev()
                    .flat_map(|(at, block)| block.look.styles(self.skip(at)).rev()),
            )
    }

    pub(super) fn restyle(&mut self, reclaim: &mut Reclaim) {
        let skip = self.skip(0);
        for (at, look) in self
            .blocks
            .iter_mut()
            .map(|block| &mut block.look)
            .chain([&mut self.open.look])
            .enumerate()
        {
            look.restyle(if at == 0 { skip } else { 0 }, reclaim);
        }
    }

    pub(super) fn tiles(&self) -> impl Iterator<Item = (usize, &Tile)> {
        let front = self.front;
        let opened = self.end() - self.open.rows();
        self.blocks
            .iter()
            .map(|block| (block.first, &block.look))
            .chain([(opened, &self.open.look)])
            .flat_map(|(first, look)| look.extras.iter().map(move |extras| (first, extras)))
            .flat_map(move |(first, (row, extras))| {
                extras
                    .tiles
                    .iter()
                    .map(move |tile| (first + usize::from(*row) - front, tile))
            })
    }

    pub(super) fn each_tiles(&mut self, mut change: impl FnMut(usize, &mut Vec<Tile>)) {
        let front = self.front;
        let opened = self.end() - self.open.rows();
        for (first, look) in self
            .blocks
            .iter_mut()
            .map(|block| (block.first, &mut block.look))
            .chain([(opened, &mut self.open.look)])
        {
            look.extras.retain_mut(|(row, extras)| {
                change(first + usize::from(*row) - front, &mut extras.tiles);
                !extras.is_empty()
            });
        }
    }

    pub(super) fn replica(&self, output: Option<usize>, tags: u8) -> History {
        let mut replica = History {
            blocks: self.blocks.iter().map(Block::replica).collect(),
            open: self.open.replica(),
            counted: self.front,
            lost: 0,
            ..*self
        };
        if let Some(index) = output {
            replica.tag(index, tags);
        }
        replica
    }

    pub(super) fn split_off(&mut self, at: usize) -> History {
        if at == 0 {
            return mem::take(self);
        }
        if at == self.len {
            return History::default();
        }
        self.turn = 0;
        let front = self.front + at;
        let len = self.len - at;
        let (block, row) = self.place(at);
        self.len = at;
        let Some(index) = block else {
            let open = self.open.split_off(row);
            return History {
                open,
                front,
                counted: front,
                len,
                ..History::default()
            };
        };
        let mut blocks = self.blocks.split_off(index);
        let open = mem::take(&mut self.open);
        if row > 0
            && let Some(cut) = blocks.pop_front()
        {
            self.open = cut.reopen();
            blocks.push_front(self.open.split_off(row).seal(front));
        }
        History {
            blocks,
            open,
            front,
            turn: 0,
            counted: front,
            lost: 0,
            len,
        }
    }

    fn join(&mut self, mut block: Block) {
        let rows = block.rows();
        if rows < ROWS && self.open.rows() + rows <= ROWS {
            for row in 0..rows {
                self.open.copy(block.line(row));
            }
        } else {
            if self.open.rows() > 0 {
                self.seal();
            }
            block.first = self.end();
            self.blocks.push_back(block);
        }
        self.len += rows;
    }

    fn join_all(&mut self, later: History) {
        if self.len == 0 {
            *self = later;
            return;
        }
        for block in later.blocks {
            self.join(block);
        }
        let rows = later.open.rows();
        if rows == 0 {
            return;
        }
        if self.open.rows() + rows <= ROWS {
            for row in 0..rows {
                self.open.copy(later.open.line(row));
            }
        } else {
            self.seal();
            self.open = later.open;
        }
        self.len += rows;
    }

    pub(super) fn renew(&mut self, range: Range<usize>, cols: usize) -> usize {
        if range.is_empty() {
            return 0;
        }
        let later = self.split_off(range.end);
        let old = self.split_off(range.start);
        let kept = self.len;
        let skip = old.skip(0);
        let mut strip = Strip::default();
        let mut logical = Logical::default();
        let mut joined = false;
        let mut open = Some(old.open);
        for (at, block) in old
            .blocks
            .into_iter()
            .chain(std::iter::from_fn(|| {
                open.take()
                    .filter(|open| open.rows() > 0)
                    .map(|mut open| open.seal(0))
            }))
            .enumerate()
        {
            let skip = if at == 0 { skip } else { 0 };
            if !joined && skip == 0 && block.fits(cols) {
                self.join(block);
                continue;
            }
            for row in skip..block.rows() {
                let line = block.line(row);
                if !joined && line.fits(cols) {
                    self.copy(line);
                    continue;
                }
                strip.push(line);
                joined = line.flags() & WRAPPED != 0;
                if !joined {
                    self.settle(&mut strip, &mut logical, cols);
                }
            }
        }
        if !strip.is_empty() {
            self.settle(&mut strip, &mut logical, cols);
        }
        let count = self.len - kept;
        self.join_all(later);
        self.turn = 0;
        count
    }

    fn copy(&mut self, line: Kept<'_>) {
        if self.open.is_full() {
            self.seal();
        }
        self.open.copy(line);
        self.len += 1;
    }

    fn settle(&mut self, strip: &mut Strip, logical: &mut Logical, cols: usize) {
        if strip.is_text() {
            strip.rewind();
            while self.cut(strip, cols) {}
            strip.clear();
            return;
        }
        for line in strip.lines() {
            line.unload(logical);
        }
        strip.clear();
        logical.split(cols, None, |cells, extras, epoch, tags| {
            self.append(cells, extras, epoch, tags);
        });
        logical.clear();
    }

    fn cut(&mut self, strip: &mut Strip, cols: usize) -> bool {
        if self.open.is_full() {
            self.seal();
        }
        self.len += 1;
        strip.cut(cols, &mut self.open)
    }
}
