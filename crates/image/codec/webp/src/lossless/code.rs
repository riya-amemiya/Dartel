use super::bits::Bits;
use super::{LENGTHS, LITERALS};

const ORDER: [usize; 19] = [
    17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const ROOT: u32 = 11;
const DISTANCES: usize = 40;
const LINK: u32 = 0x8000_0000;

pub(super) struct Code {
    table: Box<[u32]>,
    root: u32,
    mask: usize,
}

impl Code {
    fn new(lengths: &[u8]) -> Option<Code> {
        let mut counts = [0_u16; 16];
        let mut longest = 0;
        let mut last = 0;
        for (symbol, &length) in lengths.iter().enumerate() {
            counts[usize::from(length)] += 1;
            if length != 0 {
                longest = longest.max(u32::from(length));
                last = symbol;
            }
        }
        counts[0] = 0;
        match counts
            .iter()
            .map(|&count| usize::from(count))
            .sum::<usize>()
        {
            0 => return None,
            1 => {
                return Some(Code {
                    table: Box::new([last as u32]),
                    root: 0,
                    mask: 0,
                });
            }
            _ => {}
        }
        if counts[1..]
            .iter()
            .fold(1_i32, |open, &count| 2 * open - i32::from(count))
            != 0
        {
            return None;
        }
        let root = longest.min(ROOT);
        let mask = (1 << root) - 1;
        let mut first = [0_u32; 16];
        let mut code = 0;
        for length in 1..16 {
            code = (code + u32::from(counts[length - 1])) << 1;
            first[length] = code;
        }
        let mut extra = vec![0_u32; 1 << root];
        let mut next = first;
        for &length in lengths.iter().filter(|&&length| u32::from(length) > root) {
            let reversed = reverse(next[usize::from(length)], length);
            next[usize::from(length)] += 1;
            let slot = &mut extra[reversed & mask];
            *slot = (*slot).max(u32::from(length) - root);
        }
        let mut table = vec![0_u32; 1 << root];
        let mut offsets = vec![0_u32; 1 << root];
        for (prefix, &bits) in extra.iter().enumerate() {
            if bits > 0 {
                offsets[prefix] = table.len() as u32;
                table[prefix] = LINK | (root + bits) << 16 | table.len() as u32;
                table.resize(table.len() + (1 << bits), 0);
            }
        }
        let mut next = first;
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let reversed = reverse(next[usize::from(length)], length);
            next[usize::from(length)] += 1;
            let length = u32::from(length);
            if length <= root {
                for index in (reversed..1 << root).step_by(1 << length) {
                    table[index] = length << 16 | symbol as u32;
                }
            } else {
                let prefix = reversed & mask;
                let base = offsets[prefix] as usize;
                for index in ((reversed >> root)..1 << extra[prefix]).step_by(1 << (length - root))
                {
                    table[base + index] = (length - root) << 16 | symbol as u32;
                }
            }
        }
        Some(Code {
            table: table.into_boxed_slice(),
            root,
            mask,
        })
    }

    #[inline]
    pub(super) fn read(&self, bits: &mut Bits<'_>) -> usize {
        let entry = self.table[bits.hold as usize & self.mask];
        if entry < LINK {
            bits.skip(entry >> 16);
            return (entry & 0xFFFF) as usize;
        }
        bits.skip(self.root);
        let entry = self.table[(entry & 0xFFFF) as usize
            + (bits.hold as usize & ((1 << (((entry & !LINK) >> 16) - self.root)) - 1))];
        bits.skip(entry >> 16);
        (entry & 0xFFFF) as usize
    }

    fn only(&self) -> Option<u32> {
        (self.root == 0).then(|| self.table[0])
    }
}

fn reverse(code: u32, length: u8) -> usize {
    usize::from((code as u16).reverse_bits() >> (16 - length))
}

pub(super) struct Group {
    pub(super) green: Code,
    pub(super) red: Code,
    pub(super) blue: Code,
    pub(super) alpha: Code,
    pub(super) distance: Code,
    pub(super) literal: Option<u32>,
}

fn code(bits: &mut Bits<'_>, size: usize) -> Option<Code> {
    let mut lengths = vec![0_u8; size];
    if bits.take(1) == 1 {
        let pair = bits.take(1) == 1;
        let width = 1 + 7 * bits.take(1) as u32;
        let first = bits.take(width);
        let second = pair.then(|| bits.take(8));
        for symbol in [Some(first), second].into_iter().flatten() {
            if let Some(length) = lengths.get_mut(symbol) {
                *length = 1;
            }
        }
    } else {
        let mut table = [0_u8; 19];
        for &index in &ORDER[..bits.take(4) + 4] {
            table[index] = bits.take(3) as u8;
        }
        let lengths_code = Code::new(&table)?;
        let mut limit = if bits.take(1) == 1 {
            let width = 2 + 2 * bits.take(3) as u32;
            Some(2 + bits.take(width)).filter(|&limit| limit <= size)?
        } else {
            size
        };
        let mut symbol = 0;
        let mut previous = 8;
        while symbol < size && limit > 0 {
            limit -= 1;
            bits.ensure(15);
            match lengths_code.read(bits) {
                length @ 0..16 => {
                    lengths[symbol] = length as u8;
                    symbol += 1;
                    if length != 0 {
                        previous = length as u8;
                    }
                }
                repeat => {
                    let (extra, base, value) = match repeat {
                        16 => (2, 3, previous),
                        17 => (3, 3, 0),
                        _ => (7, 11, 0),
                    };
                    let end = symbol + base + bits.take(extra);
                    lengths.get_mut(symbol..end)?.fill(value);
                    symbol = end;
                }
            }
        }
    }
    if bits.overrun() {
        return None;
    }
    Code::new(&lengths)
}

pub(super) fn group(bits: &mut Bits<'_>, cache: usize) -> Option<Group> {
    let green = code(bits, LITERALS + LENGTHS + cache)?;
    let red = code(bits, LITERALS)?;
    let blue = code(bits, LITERALS)?;
    let alpha = code(bits, LITERALS)?;
    Some(Group {
        literal: red
            .only()
            .zip(blue.only())
            .zip(alpha.only())
            .map(|((red, blue), alpha)| alpha << 24 | red << 16 | blue),
        green,
        red,
        blue,
        alpha,
        distance: code(bits, DISTANCES)?,
    })
}
