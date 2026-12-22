use std::mem;
use std::ops::Range;

use super::cell::Cell;
use super::row::{CUT, Logical, OUTPUT, PROMPT, Row, WRAPPED};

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
    history_limit: usize,
    passed: usize,
    epoch: u32,
    lost: u32,
    stale: Option<Box<(Stamp, usize)>>,
}

fn latest(rows: &[Row]) -> u32 {
    rows.iter().map(Row::epoch).max().unwrap_or(0)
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
        self.rows.len() - self.lines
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
        self.lost > epoch
    }

    pub(super) fn last_text(&self) -> Option<usize> {
        (0..self.total())
            .rev()
            .find(|&index| self.absolute(index).occupied() > 0)
    }

    pub(super) fn first_since(&self, epoch: u32) -> Option<usize> {
        let changed = self.rows().position(|row| row.epoch() > epoch)?;
        (0..changed)
            .rev()
            .take_while(|&index| self.absolute(index).is_wrapped())
            .last()
            .or(Some(changed))
    }

    #[inline]
    #[must_use]
    pub fn total(&self) -> usize {
        self.rows.len()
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
        &self.rows[self.slot(self.history() + line)]
    }

    #[inline]
    #[must_use]
    pub fn absolute(&self, index: usize) -> &Row {
        &self.rows[self.slot(index)]
    }

    pub fn rows(&self) -> impl DoubleEndedIterator<Item = &Row> {
        self.rows[self.head..].iter().chain(&self.rows[..self.head])
    }

    #[inline]
    pub(super) fn row_mut(&mut self, line: usize) -> &mut Row {
        let slot = self.slot(self.history() + line);
        let row = &mut self.rows[slot];
        row.set_epoch(self.epoch);
        row
    }

    pub(super) fn rows_mut(&mut self) -> impl Iterator<Item = &mut Row> {
        let (wrapped, leading) = self.rows.split_at_mut(self.head);
        leading.iter_mut().chain(wrapped)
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
        let top = self.slot(self.history());
        if let Ok([row, spare]) = self.rows.get_disjoint_mut([top, self.head]) {
            row.stow(spare);
        }
        self.lost = self.lost.max(self.rows[self.head].epoch());
        self.rows[self.head].reset(self.cols, blank);
        self.head = if self.head + 1 == self.rows.len() {
            self.passed += self.rows.len();
            0
        } else {
            self.head + 1
        };
    }

    fn feed(&mut self, blank: Cell) {
        if self.history() >= self.history_limit {
            self.recycle(blank);
        } else {
            self.settle();
            let top = self.history();
            self.rows.push(Row::new(0, Cell::default()));
            let last = self.rows.len() - 1;
            if let Ok([row, spare]) = self.rows.get_disjoint_mut([top, last]) {
                row.stow(spare);
                spare.reset(self.cols, blank);
            }
            self.passed += 1;
        }
    }

    fn roll(&mut self, top: usize, bottom: usize, count: usize, down: bool) {
        let base = self.history();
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
            && self.history() == self.history_limit
            && (keep || self.history_limit == 0)
        {
            self.recycle(blank);
            return usize::from(self.history_limit > 0);
        }
        self.shift_up(top, bottom, count, blank, keep)
    }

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
                for index in (self.history() + bottom..self.rows.len() - 1).rev() {
                    self.swap(index, index + 1);
                }
            }
            return count;
        }
        if top == 0 && bottom + 1 == self.lines && self.history() == 0 {
            let lost = self.lost;
            for _ in 0..count {
                self.recycle(blank);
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
        let slot = self.slot(self.history() + line);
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

    pub(super) fn tag(&mut self, index: usize, tags: u8) {
        let slot = self.slot(index);
        self.rows[slot].tag(tags);
    }

    pub(super) fn cut(&mut self, index: usize) {
        for row in &mut self.rows {
            row.untag(CUT);
        }
        self.tag(index, CUT);
    }

    pub(super) fn tag_prompt(&mut self, line: usize, tags: u8) -> bool {
        let found = (0..=self.history() + line)
            .rev()
            .find(|&index| self.absolute(index).tags() & PROMPT != 0);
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
        self.settle();
        self.rows.drain(..self.history().saturating_sub(kept));
    }

    pub(super) fn replica(&self, history: bool, scrolls: bool) -> Grid {
        let first = if history { 0 } else { self.history() };
        let output = (first..self.total())
            .rev()
            .find(|&index| self.absolute(index).is_output());
        Grid {
            rows: (first..self.total())
                .map(|index| {
                    self.absolute(index)
                        .replica(if output == Some(index) { OUTPUT } else { 0 })
                })
                .collect(),
            ..Grid::new(self.lines, self.cols, if scrolls { usize::MAX } else { 0 })
        }
    }

    pub(super) fn resize(
        &mut self,
        lines: usize,
        cols: usize,
        cursor: (usize, usize),
        blank: Cell,
        reflow: bool,
    ) -> (usize, usize) {
        self.settle();
        let stale = self.take_stale();
        let needed = lines.max(self.lines);
        let (stale, (line, column)) = if reflow && cols != self.cols {
            self.reflow(needed, cols, cursor, blank)
        } else {
            (self.refresh(stale, needed), cursor)
        };
        let line = if lines < self.lines {
            let trimmed = (self.lines - lines).min(self.lines - 1 - line);
            let first = self.history();
            self.rows.truncate(self.rows.len() - trimmed);
            let last = self.rows.len() - lines;
            for row in &mut self.rows[first..last] {
                row.compact();
            }
            line + lines + trimmed - self.lines
        } else {
            let restored = (lines - self.lines).min(self.history());
            self.rows
                .extend((0..lines - self.lines - restored).map(|_| Row::new(cols, blank)));
            line + restored
        };
        self.lines = lines;
        self.cols = cols;
        self.leave_stale(stale);
        let base = self.history();
        for row in &mut self.rows[base..] {
            row.resize(cols, blank);
        }
        (line, column.min(cols - 1))
    }

    fn reflow(
        &mut self,
        needed: usize,
        cols: usize,
        cursor: (usize, usize),
        blank: Cell,
    ) -> (usize, (usize, usize)) {
        let top = self.history();
        let target = top + cursor.0;
        while self.rows.len() > target + 1
            && self.rows.last().is_some_and(|row| {
                row.occupied() == 0 && !row.is_wrapped() && row.tiles().is_empty()
            })
        {
            self.rows.pop();
        }
        let start = (0..top)
            .rev()
            .take_while(|&index| self.rows[index].is_wrapped())
            .last()
            .unwrap_or(top);
        let (rows, placed) = rewrap(
            self.rows.drain(start..),
            cols,
            blank,
            Some((target - start, cursor.1)),
        );
        let below = rows.len() - placed.0;
        self.rows.extend(rows);
        self.cols = cols;
        let stale = self.refresh(start, needed);
        let line = self.rows.len() - below;
        self.rows
            .extend((self.rows.len()..self.lines).map(|_| Row::new(cols, blank)));
        (stale, (line.saturating_sub(self.history()), placed.1))
    }

    fn take_stale(&mut self) -> usize {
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
            self.lost = self.lost.max(latest(&self.rows[..dropped]));
            self.rows.drain(..dropped);
        }
    }

    fn line_end(&self, start: usize, limit: usize, needed: usize) -> usize {
        let mut end = start;
        let mut found = 0;
        while end < limit && found < needed {
            let mut cells = 0;
            loop {
                cells += self.rows[end].occupied();
                end += 1;
                if end == limit || !self.rows[end - 1].is_wrapped() {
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
                cells += self.rows[start].occupied();
                if start == 0 || !self.rows[start - 1].is_wrapped() {
                    break;
                }
            }
            found += cells.div_ceil(self.cols).max(1);
        }
        start
    }

    fn renew(&mut self, range: Range<usize>) -> usize {
        let (rows, _) = rewrap(
            self.rows[range.clone()]
                .iter_mut()
                .map(|row| mem::replace(row, Row::new(0, Cell::default()))),
            self.cols,
            Cell::default(),
            None,
        );
        let count = rows.len();
        self.rows.splice(range, rows);
        count
    }

    fn refresh(&mut self, stale: usize, needed: usize) -> usize {
        let start = self.line_start(stale, needed.saturating_sub(self.rows.len() - stale));
        self.renew(start..stale);
        start
    }

    pub(super) fn refresh_view(&mut self, last: usize, offset: usize) -> usize {
        let stale = self.take_stale();
        if offset == 0 || last >= stale {
            let stale = self.refresh(stale, self.lines + offset);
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
        self.rows.len() - 1 - bottom.saturating_sub(below + 1)
    }

    pub(super) fn refresh_all(&mut self, offset: usize) -> usize {
        let stale = self.take_stale();
        self.settle();
        let last = self.rows.len() - 1 - offset;
        if last >= stale {
            self.renew(0..stale);
            self.leave_stale(0);
            return offset;
        }
        let end = self.line_end(last, stale, 1);
        let below = end - 1 - last;
        self.renew(end..stale);
        let count = self.renew(0..end);
        let offset = self.rows.len() - 1 - count.saturating_sub(below + 1);
        self.leave_stale(0);
        offset
    }

    pub(super) fn is_stale(&self) -> bool {
        self.stale.is_some()
    }
}

fn rewrap(
    rows: impl Iterator<Item = Row>,
    cols: usize,
    blank: Cell,
    cursor: Option<(usize, usize)>,
) -> (Vec<Row>, (usize, usize)) {
    let mut rewrapped = Vec::with_capacity(rows.size_hint().0);
    let mut logical = Logical::default();
    let mut offset = None;
    let mut placed = (0, 0);
    for (index, row) in rows.enumerate() {
        let wrapped = row.is_wrapped();
        let keep = match cursor {
            Some((line, column)) if line == index => {
                offset = Some(logical.cells.len() + column);
                row.occupied().max(column)
            }
            _ => row.occupied(),
        };
        row.unload(keep, &mut logical);
        if !wrapped {
            placed =
                split(&mut rewrapped, &mut logical, cols, blank, offset.take()).unwrap_or(placed);
            logical.clear();
        }
    }
    if !logical.cells.is_empty() || !logical.tiles.is_empty() || offset.is_some() {
        placed = split(&mut rewrapped, &mut logical, cols, blank, offset).unwrap_or(placed);
    }
    (rewrapped, placed)
}

fn split(
    rows: &mut Vec<Row>,
    logical: &mut Logical,
    cols: usize,
    blank: Cell,
    cursor: Option<usize>,
) -> Option<(usize, usize)> {
    let Logical {
        cells,
        marks,
        tiles,
        tags,
        epoch,
        command,
    } = logical;
    let mut start = 0;
    let mut placed = None;
    loop {
        let limit = (start + cols).min(cells.len());
        let end = limit - usize::from(cells.get(limit).is_some_and(|cell| cell.is_spacer()));
        if placed.is_none()
            && let Some(offset) = cursor.filter(|&offset| offset < end || end == cells.len())
        {
            placed = Some((rows.len(), (offset - start).min(cols - 1)));
        }
        rows.push(
            Row::assemble(
                &cells[start..end],
                marks
                    .iter()
                    .filter(|&&(at, _)| (start..end).contains(&at))
                    .map(|&(at, c)| ((at - start) as u16, c)),
                tiles
                    .extract_if(.., |(at, _)| *at < end || end == cells.len())
                    .map(|(_, tile)| tile)
                    .collect(),
                cols,
                blank,
                *epoch,
                if start == 0 { *tags } else { 0 } | if end < cells.len() { WRAPPED } else { 0 },
            )
            .with_command(command.take()),
        );
        if end == cells.len() {
            return placed;
        }
        start = end;
    }
}
