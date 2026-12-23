mod edit;
mod extras;

use std::sync::Arc;

use super::cell::Cell;
use super::graphics::Tile;

pub(crate) const MAX_MARKS: usize = 8;

pub(super) const PROMPT: u8 = 1;
pub(super) const OUTPUT: u8 = 1 << 1;
pub(super) const FAILED: u8 = 1 << 2;
pub(super) const INPUT: u8 = 1 << 3;
pub(super) const WRAPPED: u8 = 1 << 4;
pub(super) const CUT: u8 = 1 << 5;

#[derive(Clone, Debug)]
pub(super) struct Started {
    pub(super) number: u64,
    pub(super) line: Option<Arc<str>>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Extras {
    pub(super) marks: Vec<(u16, char)>,
    pub(super) tiles: Vec<Tile>,
    pub(super) command: Option<Started>,
}

impl Extras {
    pub(super) fn boxed(self) -> Option<Box<Extras>> {
        (!self.is_empty()).then(|| Box::new(self))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.tiles.is_empty() && self.command.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    cells: Vec<Cell>,
    extras: Option<Box<Extras>>,
    epoch: u32,
    used: u16,
    wide: bool,
    tags: u8,
}

#[derive(Default)]
pub(super) struct Logical {
    pub(super) cells: Vec<Cell>,
    pub(super) marks: Vec<(usize, char)>,
    pub(super) tiles: Vec<(usize, Tile)>,
    pub(super) tags: u8,
    pub(super) epoch: u32,
    pub(super) command: Option<Started>,
}

impl Logical {
    pub(super) fn clear(&mut self) {
        self.cells.clear();
        self.marks.clear();
        self.tiles.clear();
        self.tags = 0;
        self.epoch = 0;
        self.command = None;
    }

    pub(super) fn join(
        &mut self,
        base: usize,
        keep: usize,
        flags: u8,
        epoch: u32,
        extras: Option<Extras>,
    ) {
        self.tags |= flags & !WRAPPED;
        self.epoch = self.epoch.max(epoch);
        if let Some(Extras {
            marks,
            tiles,
            command,
        }) = extras
        {
            self.command = command.or(self.command.take());
            self.tiles
                .extend(tiles.into_iter().map(|tile| (base, tile)));
            self.marks.extend(
                marks
                    .iter()
                    .filter(|&&(column, _)| usize::from(column) < keep)
                    .map(|&(column, c)| (base + usize::from(column), c)),
            );
        }
    }

    pub(super) fn split(
        &mut self,
        cols: usize,
        cursor: Option<usize>,
        mut emit: impl FnMut(&[Cell], Option<Box<Extras>>, u32, u8),
    ) -> Option<(usize, usize)> {
        let Logical {
            cells,
            marks,
            tiles,
            tags,
            epoch,
            command,
        } = self;
        let mut placed = None;
        let mut start = 0;
        for row in 0.. {
            let limit = (start + cols).min(cells.len());
            let end = limit - usize::from(cells.get(limit).is_some_and(|cell| cell.is_spacer()));
            if placed.is_none()
                && let Some(offset) = cursor.filter(|&offset| offset < end || end == cells.len())
            {
                placed = Some((row, (offset - start).min(cols - 1)));
            }
            emit(
                &cells[start..end],
                Extras {
                    marks: marks
                        .iter()
                        .filter(|&&(at, _)| (start..end).contains(&at))
                        .map(|&(at, c)| ((at - start) as u16, c))
                        .collect(),
                    tiles: tiles
                        .extract_if(.., |(at, _)| *at < end || end == cells.len())
                        .map(|(_, tile)| tile)
                        .collect(),
                    command: command.take(),
                }
                .boxed(),
                *epoch,
                if start == 0 { *tags } else { 0 } | if end < cells.len() { WRAPPED } else { 0 },
            );
            if end == cells.len() {
                break;
            }
            start = end;
        }
        placed
    }
}

fn extent(cells: &[Cell]) -> usize {
    cells
        .iter()
        .rposition(|&cell| cell != Cell::default())
        .map_or(0, |last| last + 1)
}

#[inline]
fn reach(cols: usize, blank: Cell) -> u16 {
    if blank == Cell::default() {
        0
    } else {
        cols as u16
    }
}

impl Row {
    pub(super) fn new(cols: usize, blank: Cell) -> Row {
        Row {
            cells: vec![blank; cols],
            extras: None,
            epoch: 0,
            used: reach(cols, blank),
            wide: false,
            tags: 0,
        }
    }

    pub(super) fn assemble(
        cells: Vec<Cell>,
        extras: Option<Box<Extras>>,
        epoch: u32,
        tags: u8,
    ) -> Row {
        Row {
            extras,
            epoch,
            used: cells.len() as u16,
            wide: cells.iter().any(|cell| cell.is_wide() || cell.is_spacer()),
            tags,
            cells,
        }
    }

    #[inline]
    pub(super) fn stow(&mut self, spare: &mut Row) {
        let kept = extent(&self.cells[..usize::from(self.used)]);
        if kept * 2 > self.cells.len() {
            return;
        }
        let content = &self.cells[..kept];
        if spare.cells.capacity() < kept || spare.cells.capacity() > kept * 2 {
            spare.cells = content.to_vec();
        } else {
            spare.cells.clear();
            spare.cells.extend_from_slice(content);
        }
        std::mem::swap(&mut self.cells, &mut spare.cells);
        spare.used = kept as u16;
        self.used = kept as u16;
    }

    pub(super) fn unload(mut self, keep: usize, logical: &mut Logical) {
        logical.join(
            logical.cells.len(),
            keep,
            self.tags,
            self.epoch,
            self.extras.take().map(|extras| *extras),
        );
        logical.cells.extend(
            self.cells
                .into_iter()
                .chain(std::iter::repeat(Cell::default()))
                .take(keep),
        );
    }

    pub(super) fn replica(&self, tags: u8) -> Row {
        Row {
            cells: self.cells.iter().map(|cell| cell.unstyled()).collect(),
            extras: self.extras.as_ref().and_then(|extras| {
                Extras {
                    marks: extras.marks.clone(),
                    ..Extras::default()
                }
                .boxed()
            }),
            tags: self.tags & WRAPPED | tags,
            ..*self
        }
    }

    #[inline]
    pub(super) fn written(&self) -> &[Cell] {
        &self.cells[..usize::from(self.used)]
    }

    #[inline]
    pub(super) fn is_wide(&self) -> bool {
        self.wide
    }

    #[inline]
    pub(super) fn is_simple(&self) -> bool {
        !self.wide && self.extras.is_none()
    }

    #[inline]
    pub(super) fn extras(&self) -> Option<&Extras> {
        self.extras.as_deref()
    }

    #[inline]
    pub(super) fn take_extras(&mut self) -> Option<Box<Extras>> {
        self.extras.take()
    }

    #[inline]
    #[must_use]
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    #[inline]
    #[must_use]
    pub fn cell(&self, column: usize) -> Cell {
        self.cells.get(column).copied().unwrap_or_default()
    }

    #[inline]
    pub(super) fn cells_mut(&mut self) -> &mut [Cell] {
        &mut self.cells
    }

    #[inline]
    #[must_use]
    pub fn is_wrapped(&self) -> bool {
        self.tags & WRAPPED != 0
    }

    #[inline]
    pub(super) fn set_wrapped(&mut self, wrapped: bool) {
        self.tags = if wrapped {
            self.tags | WRAPPED
        } else {
            self.tags & !WRAPPED
        };
    }

    #[inline]
    #[must_use]
    pub fn is_prompt(&self) -> bool {
        self.tags & PROMPT != 0
    }

    #[inline]
    #[must_use]
    pub fn is_output(&self) -> bool {
        self.tags & OUTPUT != 0
    }

    #[inline]
    #[must_use]
    pub fn is_failed(&self) -> bool {
        self.tags & FAILED != 0
    }

    #[inline]
    pub(super) fn is_input(&self) -> bool {
        self.tags & INPUT != 0
    }

    #[inline]
    pub(super) fn tags(&self) -> u8 {
        self.tags & !WRAPPED
    }

    #[inline]
    pub(super) fn flags(&self) -> u8 {
        self.tags
    }

    #[inline]
    pub(super) fn tag(&mut self, tags: u8) {
        self.tags |= tags;
    }

    #[inline]
    pub(super) fn epoch(&self) -> u32 {
        self.epoch
    }

    #[inline]
    pub(super) fn set_epoch(&mut self, epoch: u32) {
        self.epoch = epoch;
    }

    #[inline]
    pub(super) fn untag(&mut self, tags: u8) {
        self.tags &= !tags;
    }

    #[inline]
    #[must_use]
    pub fn used(&self) -> usize {
        usize::from(self.used)
    }

    #[must_use]
    pub fn occupied(&self) -> usize {
        self.written()
            .iter()
            .rposition(|cell| !cell.is_blank())
            .map_or(0, |last| last + 1)
    }
}
