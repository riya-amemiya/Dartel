use std::mem;
use std::ops::Range;

use super::cell::Cell;
use super::graphics::Tile;
use super::history::{History, Line, Sealed};
use super::row::{CUT, Logical, OUTPUT, Row};
use super::style::{Reclaim, StyleId};

const RECENT: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    history: usize,
    scrolled: usize,
    lines: usize,
    cols: usize,
    limit: usize,
    stale: bool,
}

impl Stamp {
    pub(super) fn history(self) -> usize {
        self.history
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scrolled {
    pub added: usize,
    pub dropped: usize,
}

#[derive(Clone, Debug)]
pub struct Grid {
    rows: Vec<Row>,
    head: usize,
    lines: usize,
    cols: usize,
    old: History,
    history_limit: usize,
    passed: usize,
    epoch: u32,
    lost: u32,
    stale: Option<Box<(Stamp, usize)>>,
}

impl Grid {
    pub(super) fn new(lines: usize, cols: usize, history_limit: usize) -> Grid {
        Grid {
            rows: (0..lines)
                .map(|_| Row::new(cols, Cell::default()))
                .collect(),
            head: 0,
            lines,
            cols,
            old: History::default(),
            history_limit,
            passed: 0,
            epoch: 1,
            lost: 0,
            stale: None,
        }
    }

    #[inline]
    #[must_use]
    pub fn lines(&self) -> usize {
        self.lines
    }

    #[inline]
    #[must_use]
    pub fn cols(&self) -> usize {
        self.cols
    }

    #[inline]
    #[must_use]
    pub fn history(&self) -> usize {
        self.old.len() + self.recent()
    }

    #[inline]
    fn recent(&self) -> usize {
        self.rows.len() - self.lines
    }

    #[inline]
    fn near(&self) -> usize {
        if self.history_limit > RECENT {
            0
        } else {
            self.history_limit
        }
    }

    #[inline]
    fn is_full(&self) -> bool {
        self.recent() >= self.near() && (self.near() == 0 || self.old.len() == 0)
    }

    #[must_use]
    pub fn stamp(&self) -> Stamp {
        Stamp {
            history: self.history(),
            scrolled: self.scrolled(),
            lines: self.lines,
            cols: self.cols,
            limit: self.history_limit,
            stale: self.stale.is_some(),
        }
    }

    #[must_use]
    pub fn scrolled_since(&self, stamp: Stamp) -> Option<Scrolled> {
        if (stamp.lines, stamp.cols, stamp.limit) != (self.lines, self.cols, self.history_limit)
            || stamp.stale != self.stale.is_some()
            || self.history() < stamp.history
            || self.scrolled() < stamp.scrolled
        {
            return None;
        }
        let added = self.scrolled() - stamp.scrolled;
        Some(Scrolled {
            added,
            dropped: (stamp.history + added).saturating_sub(self.history()),
        })
    }

    pub(super) fn scrolled(&self) -> usize {
        self.passed + self.head
    }

    pub(super) fn count_from(&mut self, scrolled: usize) {
        self.settle();
        self.passed = scrolled;
    }

    pub(super) fn epoch(&self) -> u32 {
        self.epoch
    }

    pub(super) fn set_epoch(&mut self, epoch: u32) {
        self.epoch = epoch;
    }

    pub(super) fn lost_since(&self, epoch: u32) -> bool {
        self.lost.max(self.old.lost()) > epoch
    }

    pub(super) fn last_text(&self) -> Option<usize> {
        self.lines_from_last()
            .find(|(_, line)| line.occupied() > 0)
            .map(|(index, _)| index)
    }

    pub(super) fn first_since(&self, epoch: u32) -> Option<usize> {
        let changed = self.rows().position(|line| line.epoch() > epoch)?;
        (0..changed)
            .rev()
            .take_while(|&index| self.absolute(index).is_wrapped())
            .last()
            .or(Some(changed))
    }

    #[inline]
    #[must_use]
    pub fn total(&self) -> usize {
        self.old.len() + self.rows.len()
    }

    #[inline]
    fn slot(&self, index: usize) -> usize {
        assert!(index < self.rows.len());
        let slot = self.head + index;
        if slot < self.rows.len() {
            slot
        } else {
            slot - self.rows.len()
        }
    }

    #[inline]
    #[must_use]
    pub fn row(&self, line: usize) -> &Row {
        &self.rows[self.slot(self.recent() + line)]
    }

    #[must_use]
    pub fn absolute(&self, index: usize) -> Line<'_> {
        match index.checked_sub(self.old.len()) {
            Some(index) => (&self.rows[self.slot(index)]).into(),
            None => self.old.line(index).into(),
        }
    }

    pub fn rows(&self) -> impl DoubleEndedIterator<Item = Line<'_>> {
        self.old
            .lines()
            .map(Line::from)
            .chain(self.live().map(Line::from))
    }

    pub(super) fn span(
        &self,
        range: Range<usize>,
    ) -> impl DoubleEndedIterator<Item = (usize, Line<'_>)> {
        let old = self.old.len();
        self.old
            .range(range.start.min(old)..range.end.min(old))
            .map(|(index, line)| (index, line.into()))
            .chain(
                (range.start.max(old)..range.end)
                    .map(move |index| (index, (&self.rows[self.slot(index - old)]).into())),
            )
    }

    fn lines_from_last(&self) -> impl Iterator<Item = (usize, Line<'_>)> {
        self.span(0..self.total()).rev()
    }

    fn live(&self) -> impl DoubleEndedIterator<Item = &Row> {
        self.rows[self.head..].iter().chain(&self.rows[..self.head])
    }

    fn live_mut(&mut self) -> impl Iterator<Item = &mut Row> {
        let (wrapped, leading) = self.rows.split_at_mut(self.head);
        leading.iter_mut().chain(wrapped)
    }

    #[inline]
    pub(super) fn row_mut(&mut self, line: usize) -> &mut Row {
        let slot = self.slot(self.recent() + line);
        let row = &mut self.rows[slot];
        row.set_epoch(self.epoch);
        row
    }

    pub(super) fn lead(&self) -> (usize, usize) {
        self.old.lead()
    }

    pub(super) fn sealed(&self, from: usize) -> impl Iterator<Item = Sealed<'_>> {
        self.old.sealed(from)
    }

    pub(super) fn styles_from_last(&self) -> impl Iterator<Item = StyleId> {
        self.live()
            .rev()
            .flat_map(|row| {
                row.cells()
                    .chunk_by(|cell, next| cell.style() == next.style())
                    .map(|run| run[0].style())
            })
            .chain(self.old.styles_from_last())
    }

    pub(super) fn restyle(&mut self, reclaim: &mut Reclaim) {
        for cell in self.rows.iter_mut().flat_map(Row::cells_mut) {
            cell.set_style(reclaim.visit(cell.style()));
        }
        self.old.restyle(reclaim);
    }

    pub(super) fn tiles(&self) -> impl Iterator<Item = (usize, &Tile)> {
        let old = self.old.len();
        self.old.tiles().chain(
            self.live().enumerate().flat_map(move |(index, row)| {
                row.tiles().iter().map(move |tile| (old + index, tile))
            }),
        )
    }

    pub(super) fn each_tiles(&mut self, mut change: impl FnMut(usize, &mut Vec<Tile>)) {
        let old = self.old.len();
        self.old.each_tiles(&mut change);
        for (index, row) in self.live_mut().enumerate() {
            row.change_tiles(|tiles| change(old + index, tiles));
        }
    }

    fn settle(&mut self) {
        self.passed += self.head;
        self.rows.rotate_left(self.head);
        self.head = 0;
    }

    fn swap(&mut self, first: usize, second: usize) {
        let (first, second) = (self.slot(first), self.slot(second));
        self.rows.swap(first, second);
    }

    #[inline]
    fn recycle(&mut self, blank: Cell) {
        if self.history_limit > RECENT {
            self.pack_first(blank);
        } else {
            self.turn(blank);
        }
    }

    #[inline]
    fn turn(&mut self, blank: Cell) {
        let top = self.slot(self.recent());
        if let Ok([row, spare]) = self.rows.get_disjoint_mut([top, self.head]) {
            row.stow(spare);
        }
        self.lost = self.lost.max(self.rows[self.head].epoch());
        self.rows[self.head].reset(self.cols, blank);
        self.advance();
    }

    #[inline(never)]
    fn pack_first(&mut self, blank: Cell) {
        let limit = self.history_limit.saturating_sub(self.recent());
        let row = &mut self.rows[self.head];
        self.old.push(row, limit);
        row.reset(self.cols, blank);
        row.set_epoch(0);
        self.advance();
    }

    #[inline]
    fn advance(&mut self) {
        self.head = if self.head + 1 == self.rows.len() {
            self.passed += self.rows.len();
            0
        } else {
            self.head + 1
        };
    }

    fn feed(&mut self, blank: Cell) {
        if self.is_full() {
            self.recycle(blank);
            return;
        }
        self.settle();
        let top = self.recent();
        self.rows.push(Row::new(0, Cell::default()));
        let last = self.rows.len() - 1;
        if let Ok([row, spare]) = self.rows.get_disjoint_mut([top, last]) {
            row.stow(spare);
            spare.reset(self.cols, blank);
        }
        self.passed += 1;
        if self.history() > self.history_limit {
            self.old.shed();
        }
    }

    fn roll(&mut self, top: usize, bottom: usize, count: usize, down: bool) {
        let base = self.recent();
        let (first, last) = (self.slot(base + top), self.slot(base + bottom));
        if first <= last {
            if down {
                self.rows[first..=last].rotate_right(count);
            } else {
                self.rows[first..=last].rotate_left(count);
            }
        } else if down {
            for line in (top + count..=bottom).rev() {
                self.swap(base + line, base + line - count);
            }
        } else {
            for line in top..bottom + 1 - count {
                self.swap(base + line, base + line + count);
            }
        }
    }

    #[inline]
    pub(super) fn scroll_up(
        &mut self,
        top: usize,
        bottom: usize,
        count: usize,
        blank: Cell,
        keep: bool,
    ) -> usize {
        if count == 1
            && top == 0
            && bottom + 1 == self.lines
            && self.is_full()
            && (keep || self.history_limit == 0)
        {
            self.recycle(blank);
            return usize::from(self.history_limit > 0);
        }
        self.shift_up(top, bottom, count, blank, keep)
    }

    #[inline(never)]
    fn shift_up(
        &mut self,
        top: usize,
        bottom: usize,
        count: usize,
        blank: Cell,
        keep: bool,
    ) -> usize {
        let count = count.min(bottom + 1 - top);
        if keep && top == 0 && self.history_limit > 0 {
            for _ in 0..count {
                self.feed(blank);
                for index in (self.recent() + bottom..self.rows.len() - 1).rev() {
                    self.swap(index, index + 1);
                }
            }
            return count;
        }
        if top == 0 && bottom + 1 == self.lines && self.history() == 0 {
            let lost = self.lost;
            for _ in 0..count {
                self.turn(blank);
            }
            if !keep {
                self.lost = lost;
            }
            return 0;
        }
        self.roll(top, bottom, count, false);
        for line in bottom + 1 - count..=bottom {
            self.wipe(line, blank);
        }
        0
    }

    fn wipe(&mut self, line: usize, blank: Cell) {
        let slot = self.slot(self.recent() + line);
        self.rows[slot].reset(self.cols, blank);
        self.rows[slot].set_epoch(0);
    }

    pub(super) fn scroll_down(&mut self, top: usize, bottom: usize, count: usize, blank: Cell) {
        let count = count.min(bottom + 1 - top);
        self.roll(top, bottom, count, true);
        for line in top..top + count {
            self.wipe(line, blank);
        }
    }

    fn tag(&mut self, index: usize, tags: u8) {
        if let Some(index) = index.checked_sub(self.old.len()) {
            let slot = self.slot(index);
            self.rows[slot].tag(tags);
        } else {
            self.old.tag(index, tags);
        }
    }

    pub(super) fn cut(&mut self, index: usize) {
        self.old.untag(CUT);
        for row in &mut self.rows {
            row.untag(CUT);
        }
        self.tag(index, CUT);
    }

    pub(super) fn tag_prompt(&mut self, line: usize, tags: u8) -> bool {
        let found = self
            .lines_from_last()
            .skip(self.lines - 1 - line)
            .find(|(_, line)| line.is_prompt())
            .map(|(index, _)| index);
        if let Some(index) = found {
            self.tag(index, tags);
        }
        found.is_some()
    }

    pub(super) fn clear(&mut self, blank: Cell) {
        for line in 0..self.lines {
            let kept = self.row(line).tags() & CUT;
            self.wipe(line, blank);
            self.row_mut(line).tag(kept);
        }
    }

    pub(super) fn clear_history(&mut self) {
        self.trim_history(0);
    }

    pub(super) fn trim_history(&mut self, kept: usize) {
        let dropped = self.history().saturating_sub(kept);
        let old = dropped.min(self.old.len());
        self.old.drop_front(old);
        self.settle();
        self.rows.drain(..dropped - old);
    }

    pub(super) fn replica(&self, history: bool, scrolls: bool) -> Grid {
        let first = if history { 0 } else { self.history() };
        let output = self
            .lines_from_last()
            .take(self.total() - first)
            .find(|(_, line)| line.is_output())
            .map(|(index, _)| index);
        let old = self.old.len();
        Grid {
            old: if history {
                self.old
                    .replica(output.filter(|&index| index < old), OUTPUT)
            } else {
                History::default()
            },
            rows: (first.max(old)..)
                .zip(self.live().skip(first.saturating_sub(old)))
                .map(|(index, row)| row.replica(if output == Some(index) { OUTPUT } else { 0 }))
                .collect(),
            ..Grid::new(self.lines, self.cols, if scrolls { usize::MAX } else { 0 })
        }
    }

    fn pull(&mut self, count: usize, rows: Vec<Row>) -> Vec<Row> {
        let near = count.min(self.rows.len());
        let recent = self.rows.split_off(self.rows.len() - near);
        self.old
            .split_off(self.old.len() + near - count)
            .lines()
            .map(|line| Line::from(line).row().into_owned())
            .chain(recent)
            .chain(rows)
            .collect()
    }

    fn pack(&mut self, count: usize) {
        for mut row in self.rows.drain(..count) {
            self.old.push(&mut row, usize::MAX);
        }
    }

    pub(super) fn pack_recent(&mut self, count: usize) -> bool {
        let recent = self.recent();
        if recent == 0 || self.is_stale() {
            return false;
        }
        self.settle();
        self.pack(count.min(recent));
        if count < recent {
            return true;
        }
        self.rows = self.rows.clone();
        false
    }

    fn keep(&mut self, mut row: Row) {
        if self.near() == 0 {
            self.old.push(&mut row, usize::MAX);
        } else {
            row.stow(&mut Row::new(0, Cell::default()));
            self.rows.push(row);
        }
    }

    pub(super) fn resize(
        &mut self,
        lines: usize,
        cols: usize,
        cursor: (usize, usize),
        reflow: bool,
    ) -> (usize, usize) {
        self.settle();
        let stale = self.take_stale();
        let needed = lines.max(self.lines);
        let mut rows = self.rows.split_off(self.recent());
        let (stale, (line, column)) = if reflow && cols != self.cols {
            self.reflow(&mut rows, needed, cols, cursor)
        } else {
            let above = needed.saturating_sub(self.total() - stale + rows.len());
            (self.refresh(stale, above), cursor)
        };
        let line = if lines < self.lines {
            let trimmed = (self.lines - lines).min(self.lines - 1 - line);
            rows.truncate(rows.len() - trimmed);
            line + lines + trimmed - self.lines
        } else {
            let restored = (lines - self.lines).min(self.total() + rows.len() - self.lines);
            rows.extend(
                (0..lines - self.lines - restored).map(|_| Row::new(cols, Cell::default())),
            );
            line + restored
        };
        let above = rows.len().saturating_sub(lines);
        for row in rows.drain(..above) {
            self.keep(row);
        }
        let screen = self.pull(lines - rows.len(), rows);
        self.rows.extend(screen);
        self.lines = lines;
        self.cols = cols;
        self.leave_stale(stale);
        let recent = self.recent();
        for row in &mut self.rows[recent..] {
            row.resize(cols, Cell::default());
        }
        (line, column.min(cols - 1))
    }

    fn reflow(
        &mut self,
        rows: &mut Vec<Row>,
        needed: usize,
        cols: usize,
        cursor: (usize, usize),
    ) -> (usize, (usize, usize)) {
        while rows.len() > cursor.0 + 1
            && rows.last().is_some_and(|row| {
                row.occupied() == 0 && !row.is_wrapped() && row.tiles().is_empty()
            })
        {
            rows.pop();
        }
        let above = self
            .lines_from_last()
            .take_while(|(_, line)| line.is_wrapped())
            .count();
        let start = self.total() - above;
        let (rewrapped, placed) = rewrap(
            self.pull(above, mem::take(rows)),
            cols,
            (above + cursor.0, cursor.1),
        );
        let below = rewrapped.len() - placed.0;
        self.cols = cols;
        let stale = self.refresh(start, needed.saturating_sub(rewrapped.len()));
        let total = self.total() + rewrapped.len();
        *rows = rewrapped;
        rows.extend((total..self.lines).map(|_| Row::new(cols, Cell::default())));
        (
            stale,
            (
                (total - below).saturating_sub(self.total() + rows.len() - self.lines),
                placed.1,
            ),
        )
    }

    fn take_stale(&mut self) -> usize {
        self.lost = self.lost.max(self.old.lost());
        self.stale
            .take()
            .and_then(|left| {
                let (stamp, rows) = *left;
                self.scrolled_since(stamp)
                    .map(|scrolled| rows.saturating_sub(scrolled.dropped))
            })
            .unwrap_or(0)
    }

    fn leave_stale(&mut self, rows: usize) {
        if rows > 0 {
            self.stale = Some(Box::new((self.stamp(), rows)));
        } else {
            let dropped = self.history().saturating_sub(self.history_limit);
            self.lose(dropped);
            self.trim_history(self.history_limit);
        }
    }

    fn lose(&mut self, count: usize) {
        self.lost = self
            .rows()
            .take(count)
            .map(Line::epoch)
            .fold(self.lost, u32::max);
    }

    fn line_end(&self, start: usize, limit: usize, needed: usize) -> usize {
        let mut end = start;
        let mut found = 0;
        while end < limit && found < needed {
            let mut cells = 0;
            loop {
                cells += self.absolute(end).occupied();
                end += 1;
                if end == limit || !self.absolute(end - 1).is_wrapped() {
                    break;
                }
            }
            found += cells.div_ceil(self.cols).max(1);
        }
        end
    }

    fn line_start(&self, end: usize, needed: usize) -> usize {
        let mut start = end;
        let mut found = 0;
        while start > 0 && found < needed {
            let mut cells = 0;
            loop {
                start -= 1;
                cells += self.absolute(start).occupied();
                if start == 0 || !self.absolute(start - 1).is_wrapped() {
                    break;
                }
            }
            found += cells.div_ceil(self.cols).max(1);
        }
        start
    }

    fn refresh(&mut self, stale: usize, above: usize) -> usize {
        let start = self.line_start(stale, above);
        self.renew(start..stale);
        start
    }

    fn renew(&mut self, range: Range<usize>) -> usize {
        let old = self.old.len();
        if range.start < old {
            self.pack(range.end.saturating_sub(old));
            return self.old.renew(range, self.cols);
        }
        let later = self.rows.split_off(range.end - old);
        let taken = self.rows.split_off(range.start - old);
        let (rewrapped, _) = rewrap(taken, self.cols, (usize::MAX, 0));
        let count = rewrapped.len();
        self.rows.extend(rewrapped);
        self.rows.extend(later);
        count
    }

    pub(super) fn refresh_view(&mut self, last: usize, offset: usize) -> usize {
        self.settle();
        let stale = self.take_stale();
        if offset == 0 || last >= stale {
            let above = offset.saturating_sub(self.history() - stale);
            let stale = self.refresh(stale, above);
            self.leave_stale(stale);
            return offset;
        }
        let end = self.line_end(last, stale, 1);
        let below = end - 1 - last;
        let start = self.line_start(end, self.lines + below);
        let bottom = start + self.renew(start..end);
        let stale = stale - end + bottom;
        let end = self.line_end(bottom, stale, self.lines.saturating_sub(bottom));
        let filled = bottom + self.renew(bottom..end);
        self.leave_stale(stale - end + filled);
        self.total() - 1 - bottom.saturating_sub(below + 1)
    }

    pub(super) fn refresh_all(&mut self, offset: usize) -> usize {
        if self.is_stale() {
            self.settle();
            self.pack(self.recent());
        }
        let stale = self.take_stale();
        let last = self.total() - 1 - offset;
        if last >= stale {
            self.renew(0..stale);
            self.leave_stale(0);
            return offset;
        }
        let end = self.line_end(last, stale, 1);
        let below = end - 1 - last;
        self.renew(end..stale);
        let count = self.renew(0..end);
        let offset = self.total() - 1 - count.saturating_sub(below + 1);
        self.leave_stale(0);
        offset
    }

    pub(super) fn is_stale(&self) -> bool {
        self.stale.is_some()
    }
}

fn rewrap(rows: Vec<Row>, cols: usize, cursor: (usize, usize)) -> (Vec<Row>, (usize, usize)) {
    if rows.is_empty() {
        return (rows, (0, 0));
    }
    let mut rewrapped = Vec::with_capacity(rows.len());
    let mut logical = Logical::default();
    let mut offset = None;
    let mut placed = (0, 0);
    let last = rows.len() - 1;
    for (index, row) in rows.into_iter().enumerate() {
        let wrapped = row.is_wrapped();
        let keep = if cursor.0 == index {
            offset = Some(logical.cells.len() + cursor.1);
            row.occupied().max(cursor.1)
        } else {
            row.occupied()
        };
        row.unload(keep, &mut logical);
        if !wrapped
            || index == last
                && (!logical.cells.is_empty() || !logical.tiles.is_empty() || offset.is_some())
        {
            let first = rewrapped.len();
            placed = logical
                .split(cols, offset.take(), |cells, extras, epoch, tags| {
                    rewrapped.push(Row::assemble(cells.to_vec(), extras, epoch, tags));
                })
                .map_or(placed, |(line, column)| (first + line, column));
            logical.clear();
        }
    }
    (rewrapped, placed)
}
