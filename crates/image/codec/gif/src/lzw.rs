use super::{SLACK, TABLE};

pub(super) struct Table {
    pub(super) starts: Vec<u64>,
    pub(super) links: Vec<u32>,
    pub(super) lengths: Vec<u16>,
}

fn spell(starts: &[u64], links: &[u32], code: usize, length: usize, target: &mut [u8]) {
    let (start, rest) = target.split_at_mut(SLACK);
    start.copy_from_slice(&starts[code & 0xFFF].to_le_bytes());
    let mut walk = code;
    for slot in rest[..length.saturating_sub(SLACK)].iter_mut().rev() {
        let link = links[walk & 0xFFF];
        *slot = link as u8;
        walk = (link >> 8) as usize;
    }
}

pub(super) struct Sink<'a, F> {
    pub(super) buffer: &'a mut [u8],
    pub(super) chunk: usize,
    pub(super) filled: usize,
    pub(super) room: usize,
    pub(super) done: usize,
    pub(super) total: usize,
    pub(super) emit: F,
}

impl<F: FnMut(usize, &[u8]) -> Option<()>> Sink<'_, F> {
    fn flush(&mut self) -> Option<bool> {
        (self.emit)(self.done, &self.buffer[..self.filled])?;
        self.done += self.filled;
        self.filled = 0;
        self.room = self.chunk.min(self.total - self.done);
        Some(self.done == self.total)
    }

    fn put(&mut self, mut piece: &[u8]) -> Option<bool> {
        while !piece.is_empty() {
            let (head, tail) = piece.split_at((self.room - self.filled).min(piece.len()));
            self.buffer[self.filled..self.filled + head.len()].copy_from_slice(head);
            self.filled += head.len();
            piece = tail;
            if self.filled == self.room && self.flush()? {
                return Some(true);
            }
        }
        Some(false)
    }
}

pub(super) fn expand(
    table: &mut Table,
    codes: &[u8],
    bits: usize,
    minimum: u8,
    sink: &mut Sink<'_, impl FnMut(usize, &[u8]) -> Option<()>>,
) -> Option<()> {
    let clear = 1_usize << minimum;
    let starts = &mut table.starts[..TABLE];
    let links = &mut table.links[..TABLE];
    let lengths = &mut table.lengths[..TABLE];
    for (code, ((start, link), length)) in starts
        .iter_mut()
        .zip(links.iter_mut())
        .zip(lengths.iter_mut())
        .take(clear)
        .enumerate()
    {
        *start = code as u64;
        *link = code as u32;
        *length = 1;
    }
    let reset = (clear + 2, u32::from(minimum) + 1, clear << 1, None);
    let (mut next, mut size, mut grow, mut previous) = reset;
    let (mut hold, mut count, mut at) = (0_u64, 0_u32, 0_usize);
    let mut spill = [0; TABLE + SLACK];
    loop {
        if count < size {
            let word: [u8; 8] = codes
                .get(at..)
                .and_then(<[u8]>::first_chunk)
                .copied()
                .unwrap_or_default();
            hold |= u64::from_le_bytes(word) << count;
            at += (63 - count as usize) >> 3;
            count |= 0x38;
        }
        let code = (hold & ((1 << size) - 1)) as usize;
        hold >>= size;
        count -= size;
        if at * 8 - count as usize > bits || code == clear + 1 {
            break;
        }
        if code == clear {
            (next, size, grow, previous) = reset;
            continue;
        }
        match previous {
            None if code < clear => {}
            Some(prior) if code <= next => {
                if next < TABLE {
                    let head = starts[(if code == next { prior } else { code }) & 0xFFF] & 0xFF;
                    let known = lengths[prior & 0xFFF];
                    starts[next & 0xFFF] =
                        starts[prior & 0xFFF] | head.checked_shl(8 * u32::from(known)).unwrap_or(0);
                    links[next & 0xFFF] = (prior as u32) << 8 | head as u32;
                    lengths[next & 0xFFF] = known + 1;
                    next += 1;
                    if next == grow && size < 12 {
                        size += 1;
                        grow <<= 1;
                    }
                }
            }
            _ => return None,
        }
        previous = Some(code);
        let length = usize::from(lengths[code & 0xFFF]);
        let finished = if sink.filled + length <= sink.room {
            spell(
                starts,
                links,
                code,
                length,
                &mut sink.buffer[sink.filled..sink.filled + length.max(SLACK)],
            );
            sink.filled += length;
            sink.filled == sink.room && sink.flush()?
        } else {
            spell(starts, links, code, length, &mut spill[..length.max(SLACK)]);
            sink.put(&spill[..length])?
        };
        if finished {
            return Some(());
        }
    }
    sink.flush().map(|_| ())
}
