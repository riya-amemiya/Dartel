use super::block::{BLANK, Look, Open, TAIL, WORD};
use super::line::Kept;
use crate::row::WRAPPED;

const CHUNK: usize = 16;

#[derive(Debug, Default)]
pub(super) struct Strip {
    open: Open,
    runs: Vec<(u32, usize)>,
    spacers: Vec<u32>,
    columns: usize,
    column: usize,
    byte: usize,
    run: usize,
    used: usize,
    epoch: u32,
    tags: u8,
}

fn is_start(byte: u8) -> bool {
    byte & 0xC0 != 0x80
}

fn length(text: &[u8], count: usize) -> usize {
    let (chunks, _) = text.as_chunks::<CHUNK>();
    let mut left = count;
    let mut whole = 0;
    for chunk in chunks {
        let starts = chunk.iter().filter(|&&byte| is_start(byte)).count();
        if starts > left {
            break;
        }
        left -= starts;
        whole += CHUNK;
    }
    text[whole..]
        .iter()
        .enumerate()
        .filter(|&(_, &byte)| is_start(byte))
        .nth(left)
        .map_or(text.len(), |(at, _)| whole + at)
}

fn settle_runs(look: &mut Look, first: usize) -> (usize, bool) {
    let after = |ids: &[u32], id: fn(u32) -> bool| {
        ids.iter()
            .rposition(|&other| !id(other))
            .map_or(0, |last| last + 1)
    };
    let shown = first + after(&look.ids[first..], |id| id & BLANK != 0);
    let kept = shown + after(&look.ids[shown..], |id| id == BLANK);
    let blank = look.lengths[shown..]
        .iter()
        .map(|&count| usize::from(count))
        .sum();
    let end = if look.ids[first..kept].iter().all(|&id| id == 0) {
        first
    } else {
        kept
    };
    look.ids.truncate(end);
    look.lengths.truncate(end);
    (blank, kept > shown)
}

impl Strip {
    pub(super) fn push(&mut self, line: Kept<'_>) {
        self.open.copy(line);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.open.rows() == 0
    }

    pub(super) fn is_text(&self) -> bool {
        self.open.look.extras.is_empty()
    }

    pub(super) fn lines(&self) -> impl Iterator<Item = Kept<'_>> {
        (0..self.open.rows()).map(|row| self.open.line(row))
    }

    pub(super) fn clear(&mut self) {
        self.open.clear();
    }

    pub(super) fn rewind(&mut self) {
        self.runs.clear();
        self.spacers.clear();
        self.columns = 0;
        (self.column, self.byte, self.run, self.used) = (0, 0, 0, 0);
        self.epoch = self.lines().map(Kept::epoch).max().unwrap_or(0);
        self.tags = self.lines().fold(0, |tags, line| tags | line.flags()) & !WRAPPED;
        for row in 0..self.open.rows() {
            for (index, &word) in self.open.look.spacers(row).iter().enumerate() {
                let at = self.columns + index * WORD;
                let bits = u64::from(word) << (at % WORD);
                self.spacers.resize(at / WORD + 2, 0);
                self.spacers[at / WORD] |= bits as u32;
                self.spacers[at / WORD + 1] |= (bits >> WORD) as u32;
            }
            let occupied = self.open.line(row).occupied();
            let mut left = occupied;
            for run in self.open.look.runs(row) {
                let count = run.count.min(left);
                left -= count;
                match self.runs.last_mut() {
                    Some((id, total)) if *id == run.id() => *total += count,
                    _ => self.runs.push((run.id(), count)),
                }
            }
            self.columns += occupied;
        }
    }

    fn word(&self, at: usize) -> u32 {
        let read = |index: usize| u64::from(self.spacers.get(index).copied().unwrap_or(0));
        ((read(at / WORD) | read(at / WORD + 1) << WORD) >> (at % WORD)) as u32
    }

    fn push_spacers(&self, columns: usize, look: &mut Look) -> usize {
        let first = look.ids.len();
        if self.spacers.is_empty() {
            return 0;
        }
        look.ids.extend((0..columns).step_by(WORD).map(|at| {
            self.word(self.column + at) & (u32::MAX >> WORD.saturating_sub(columns - at))
        }));
        let count = look.ids[first..]
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum();
        if count == 0 {
            look.ids.truncate(first);
        }
        look.lengths.resize(look.ids.len(), 0);
        count
    }

    fn push_runs(&mut self, columns: usize, look: &mut Look) {
        let mut left = columns;
        while left > 0 {
            let (id, count) = self.runs[self.run];
            let taken = (count - self.used).min(left);
            look.run(id, taken);
            left -= taken;
            self.used += taken;
            if self.used == count {
                self.run += 1;
                self.used = 0;
            }
        }
    }

    pub(super) fn cut(&mut self, cols: usize, open: &mut Open) -> bool {
        let limit = (self.column + cols).min(self.columns);
        let columns = limit - (self.word(limit) & 1) as usize - self.column;
        let spacers = self.push_spacers(columns, &mut open.look);
        let first = open.look.ids.len();
        self.push_runs(columns, &mut open.look);
        let (blank, tail) = settle_runs(&mut open.look, first);
        let text = &self.open.text()[self.byte..];
        let length = length(text, columns - spacers);
        open.push_bytes(&text[..length - blank]);
        self.byte += length;
        self.column += columns;
        let wrapped = self.column < self.columns;
        if !wrapped {
            open.push_bytes(b"\n");
        }
        open.close(
            columns - blank,
            self.epoch,
            self.tags | if wrapped { WRAPPED } else { 0 } | if tail { TAIL } else { 0 },
        );
        self.tags = 0;
        wrapped
    }
}
