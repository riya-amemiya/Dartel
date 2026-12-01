use std::array;

use super::coefficients::UNZIG;
use super::huffman::Table;

#[derive(Default)]
pub(super) struct Tables {
    pub(super) dc: [Option<Table>; 4],
    pub(super) ac: [Option<Table>; 4],
    pub(super) quant: [Option<[u16; 64]>; 4],
    pub(super) interval: usize,
}

impl Tables {
    pub(super) fn huffman(&mut self, mut rest: &[u8]) -> Option<()> {
        while let Some((&kind, tail)) = rest.split_first() {
            let (counts, tail) = tail.split_first_chunk::<16>()?;
            let (symbols, tail) =
                tail.split_at_checked(counts.iter().map(|&count| usize::from(count)).sum())?;
            let table = Table::new(counts, symbols, kind >> 4 == 0)?;
            *match kind {
                0..=3 => &mut self.dc[usize::from(kind)],
                0x10..=0x13 => &mut self.ac[usize::from(kind & 3)],
                _ => return None,
            } = Some(table);
            rest = tail;
        }
        Some(())
    }

    pub(super) fn quantization(&mut self, mut rest: &[u8]) -> Option<()> {
        while let Some((&kind, tail)) = rest.split_first() {
            let (values, tail): ([u16; 64], &[u8]) = match kind >> 4 {
                0 => {
                    let (values, tail) = tail.split_first_chunk::<64>()?;
                    (values.map(u16::from), tail)
                }
                1 => {
                    let (values, tail) = tail.split_first_chunk::<128>()?;
                    let pairs = values.as_chunks::<2>().0;
                    (array::from_fn(|k| u16::from_be_bytes(pairs[k])), tail)
                }
                _ => return None,
            };
            let mut natural = [0; 64];
            for (&position, value) in UNZIG.iter().zip(values) {
                natural[position] = value;
            }
            *self.quant.get_mut(usize::from(kind & 15))? = Some(natural);
            rest = tail;
        }
        Some(())
    }
}
