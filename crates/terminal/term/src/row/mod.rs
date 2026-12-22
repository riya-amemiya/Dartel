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
struct Extras {
    marks: Vec<(u16, char)>,
    tiles: Vec<Tile>,
    command: Option<Started>,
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
        cells: &[Cell],
        marks: impl Iterator<Item = (u16, char)>,
        tiles: Vec<Tile>,
        cols: usize,
        blank: Cell,
        epoch: u32,
        tags: u8,
    ) -> Row {
        let marks: Vec<(u16, char)> = marks.collect();
        let kept = extent(cells);
        let padded = blank != Cell::default() || kept * 2 > cols;
        let stored = if padded { cells.len() } else { kept };
        let mut row = Row {
            cells: cells[..stored].to_vec(),
            extras: (!marks.is_empty() || !tiles.is_empty()).then(|| {
                Box::new(Extras {
                    marks,
                    tiles,
                    command: None,
                })
            }),
            epoch,
            used: reach(cols, blank).max(stored.min(cols) as u16),
            wide: cells.iter().any(|cell| cell.is_wide() || cell.is_spacer()),
            tags,
        };
        if padded {
            row.cells.resize(cols, blank);
        }
        row
    }

    pub(super) fn replica(&self, tags: u8) -> Row {
        Row {
            cells: self.cells.iter().map(|cell| cell.unstyled()).collect(),
            extras: self
                .extras
                .as_ref()
                .filter(|extras| !extras.marks.is_empty())
                .map(|extras| {
                    Box::new(Extras {
                        marks: extras.marks.clone(),
                        ..Extras::default()
                    })
                }),
            tags,
            ..*self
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

    pub(super) fn compact(&mut self) {
        let kept = extent(&self.cells[..usize::from(self.used)]);
        if kept * 2 <= self.cells.len() {
            self.cells.truncate(kept);
            self.cells.shrink_to_fit();
            self.used = kept as u16;
        }
    }

    pub(super) fn unload(self, keep: usize, logical: &mut Logical) {
        let base = logical.cells.len();
        logical.tags |= self.tags();
        logical.epoch = logical.epoch.max(self.epoch);
        if let Some(extras) = self.extras {
            let Extras {
                marks,
                tiles,
                command,
            } = *extras;
            logical.command = command.or(logical.command.take());
            logical
                .tiles
                .extend(tiles.into_iter().map(|tile| (base, tile)));
            logical.marks.extend(
                marks
                    .iter()
                    .filter(|&&(column, _)| usize::from(column) < keep)
                    .map(|&(column, c)| (base + usize::from(column), c)),
            );
        }
        logical.cells.extend(
            self.cells
                .into_iter()
                .chain(std::iter::repeat(Cell::default()))
                .take(keep),
        );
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
        self.cells[..usize::from(self.used)]
            .iter()
            .rposition(|cell| !cell.is_blank())
            .map_or(0, |last| last + 1)
    }
}
