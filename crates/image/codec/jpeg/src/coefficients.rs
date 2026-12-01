use super::huffman::Table;
use super::reader::Reader;

pub(super) const UNZIG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Clone, Copy)]
pub(super) struct Band {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) low: u32,
}

pub(super) struct Run<'a> {
    pub(super) reader: Reader<'a>,
    pub(super) predictions: Vec<i32>,
    pub(super) skipped: u32,
}

impl Run<'_> {
    pub(super) fn restart(&mut self, index: usize) -> Option<()> {
        self.reader.restart(index)?;
        self.predictions.fill(0);
        self.skipped = 0;
        Some(())
    }

    fn difference(&mut self, table: &Table, slot: usize) -> Option<i32> {
        let value = table.delta(&mut self.reader)?;
        let prediction = &mut self.predictions[slot];
        *prediction = prediction.wrapping_add(value);
        Some(*prediction)
    }

    pub(super) fn sequential(
        &mut self,
        [dc, ac]: [&Table; 2],
        slot: usize,
        quant: &[u16; 64],
        block: &mut [i32; 64],
    ) -> Option<usize> {
        let reader = &mut self.reader;
        let prediction = &mut self.predictions[slot];
        *prediction = prediction.wrapping_add(dc.delta(reader)?);
        block[0] = i32::from(*prediction as i16) * i32::from(quant[0]);
        let (mut index, mut last) = (1, 0);
        while index < 64 {
            let (zeros, value) = match ac.pair(reader)? {
                0 => {
                    let symbol = ac.unpaired(reader)?;
                    match (usize::from(symbol >> 4), symbol & 15) {
                        (15, 0) => {
                            index += 16;
                            continue;
                        }
                        (_, 0) => break,
                        (zeros, size) => (zeros, reader.value(u32::from(size))?),
                    }
                }
                pair => ((pair >> 8 & 15) as usize, pair >> 16),
            };
            index += zeros;
            let position = *UNZIG.get(index)?;
            block[position] = value * i32::from(quant[position]);
            last = index;
            index += 1;
        }
        Some(last)
    }

    pub(super) fn dc_first(
        &mut self,
        table: &Table,
        slot: usize,
        low: u32,
        block: &mut [i16; 64],
    ) -> Option<()> {
        block[0] = self.difference(table, slot)?.wrapping_shl(low) as i16;
        Some(())
    }

    pub(super) fn dc_refine(&mut self, low: u32, block: &mut [i16; 64]) -> Option<()> {
        block[0] |= i16::from(self.reader.bit()?) << low;
        Some(())
    }

    pub(super) fn ac_first(
        &mut self,
        table: &Table,
        band: Band,
        block: &mut [i16; 64],
    ) -> Option<()> {
        if self.skipped > 0 {
            self.skipped -= 1;
            return Some(());
        }
        let order = &UNZIG[band.start..=band.end];
        let reader = &mut self.reader;
        let mut index = 0;
        while index < order.len() {
            let (zeros, value) = match table.pair(reader)? {
                0 => {
                    let symbol = table.unpaired(reader)?;
                    match (symbol >> 4, symbol & 15) {
                        (15, 0) => {
                            index += 16;
                            continue;
                        }
                        (zeros, 0) => {
                            self.skipped = (1 << zeros) - 1 + reader.take(u32::from(zeros))?;
                            break;
                        }
                        (zeros, size) => (usize::from(zeros), reader.value(u32::from(size))?),
                    }
                }
                pair => ((pair >> 8 & 15) as usize, pair >> 16),
            };
            index += zeros;
            block[*order.get(index)?] = (value << band.low) as i16;
            index += 1;
        }
        Some(())
    }

    fn correct(&mut self, coefficient: &mut i16, bit: i16) -> Option<()> {
        if self.reader.bit()? && *coefficient & bit == 0 {
            *coefficient = coefficient.wrapping_add(if *coefficient >= 0 { bit } else { -bit });
        }
        Some(())
    }

    pub(super) fn ac_refine(
        &mut self,
        table: &Table,
        band: Band,
        block: &mut [i16; 64],
    ) -> Option<()> {
        let bit = 1_i16 << band.low;
        let order = &UNZIG[band.start..=band.end];
        let mut index = 0;
        if self.skipped == 0 {
            while index < order.len() {
                let symbol = table.decode(&mut self.reader)?;
                let (mut zeros, value) = match (symbol >> 4, symbol & 15) {
                    (15, 0) => (15, 0),
                    (zeros, 0) => {
                        self.skipped = (1 << zeros) + self.reader.take(u32::from(zeros))?;
                        break;
                    }
                    (zeros, _) => (zeros, if self.reader.bit()? { bit } else { -bit }),
                };
                while index < order.len() {
                    let coefficient = &mut block[order[index]];
                    if *coefficient != 0 {
                        self.correct(coefficient, bit)?;
                    } else if zeros == 0 {
                        break;
                    } else {
                        zeros -= 1;
                    }
                    index += 1;
                }
                if value != 0 {
                    block[*order.get(index)?] = value;
                }
                index += 1;
            }
        }
        if self.skipped > 0 {
            for &position in order.iter().skip(index) {
                if block[position] != 0 {
                    self.correct(&mut block[position], bit)?;
                }
            }
            self.skipped -= 1;
        }
        Some(())
    }
}
