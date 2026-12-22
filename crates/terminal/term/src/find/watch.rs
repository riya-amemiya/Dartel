use std::ops::Range;

use hc_internal::memchr::memmem::Finder;

use super::push_row;
use crate::{Grid, Modes, Stamp, Term};

#[derive(Clone, Debug)]
struct Shown {
    stamp: Stamp,
    first: usize,
    rows: Vec<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Seen {
    primary: Shown,
    alternate: Option<Shown>,
}

fn top(grid: &Grid) -> usize {
    (0..grid.history())
        .rev()
        .take_while(|&line| grid.absolute(line).is_wrapped())
        .last()
        .unwrap_or(grid.history())
}

fn unchanged(old: &[u8], new: &[u8]) -> usize {
    old.iter()
        .zip(new)
        .take_while(|(old, new)| old == new)
        .count()
}

impl Shown {
    fn of(grid: &Grid) -> Shown {
        let first = top(grid);
        Shown {
            stamp: grid.stamp(),
            first,
            rows: (first..grid.total())
                .map(|line| {
                    let mut bytes = Vec::new();
                    push_row(&mut bytes, grid.absolute(line));
                    bytes
                })
                .collect(),
        }
    }

    fn on(&self, grid: &Grid) -> Option<(usize, &[Vec<u8>])> {
        let dropped = grid.scrolled_since(self.stamp)?.dropped;
        let gone = dropped.saturating_sub(self.first).min(self.rows.len());
        Some((self.first.saturating_sub(dropped), &self.rows[gone..]))
    }
}

fn after(grid: &Grid, shown: Option<&Shown>, text: &[u8], running: bool) -> Option<Shown> {
    let (first, old) = shown
        .and_then(|shown| shown.on(grid))
        .unwrap_or_else(|| (top(grid), &[]));
    let typed = if running {
        (first..grid.total())
            .rev()
            .find(|&line| grid.absolute(line).is_output())
            .unwrap_or(first)
    } else {
        grid.total()
    };
    let mut bytes = Vec::new();
    let mut starts = Vec::with_capacity(grid.total() - first);
    let mut fresh: Vec<Range<usize>> = Vec::new();
    let mut input = false;
    for line in first..grid.total() {
        let row = grid.absolute(line);
        let start = bytes.len();
        starts.push(start);
        push_row(&mut bytes, row);
        input = !row.is_output() && (input || row.is_input());
        if input && line < typed {
            continue;
        }
        let from = start
            + old
                .get(line - first)
                .map_or(0, |old| unchanged(old, &bytes[start..]));
        match fresh.last_mut() {
            Some(last) if last.end == from => last.end = bytes.len(),
            _ => fresh.push(from..bytes.len()),
        }
    }
    let finder = Finder::new(text);
    let reach = text.len().saturating_sub(1);
    let end = fresh
        .iter()
        .filter(|range| !range.is_empty())
        .find_map(|range| {
            let from = range.start.saturating_sub(reach);
            finder
                .find(&bytes[from..(range.end + reach).min(bytes.len())])
                .map(|at| from + at + text.len())
        })?;
    let last = starts.partition_point(|&start| start < end).max(1) - 1;
    Some(Shown {
        stamp: grid.stamp(),
        first,
        rows: (0..=last)
            .map(|row| {
                let next = starts.get(row + 1).copied().unwrap_or(bytes.len());
                bytes[starts[row]..next.min(end)].to_vec()
            })
            .chain(old.iter().skip(last + 1).cloned())
            .collect(),
    })
}

impl Term {
    fn screens(&self) -> (&Grid, Option<&Grid>) {
        if self.modes.contains(Modes::ALTERNATE) {
            (&self.inactive, Some(&self.grid))
        } else {
            (&self.grid, None)
        }
    }

    #[must_use]
    pub fn seen(&self) -> Seen {
        let (primary, alternate) = self.screens();
        Seen {
            primary: Shown::of(primary),
            alternate: alternate.map(Shown::of),
        }
    }

    pub fn watch(&self, seen: &mut Seen, text: &str) -> bool {
        let (primary, alternate) = self.screens();
        let look = |grid, shown| after(grid, shown, text.as_bytes(), self.running);
        if let Some(shown) = look(primary, Some(&seen.primary)) {
            seen.primary = shown;
            return true;
        }
        let found = alternate.and_then(|grid| look(grid, seen.alternate.as_ref()));
        let hit = found.is_some();
        *seen = Seen {
            primary: Shown::of(primary),
            alternate: found.or_else(|| alternate.map(Shown::of)),
        };
        hit
    }
}
