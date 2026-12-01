use super::reader::{Reader, extend};

const LOOKAHEAD: u32 = 9;
const PAIRED: u32 = 10;

pub(super) struct Table {
    fast: [u16; 1 << LOOKAHEAD],
    pairs: [i32; 1 << PAIRED],
    largest: [i32; 17],
    offset: [i32; 17],
    values: [u8; 256],
}

impl Table {
    pub(super) fn new(counts: &[u8; 16], symbols: &[u8], dc: bool) -> Option<Table> {
        (!dc || symbols.iter().all(|&symbol| symbol <= 15)).then_some(())?;
        let mut table = Table {
            fast: [0; 1 << LOOKAHEAD],
            pairs: [0; 1 << PAIRED],
            largest: [-1; 17],
            offset: [0; 17],
            values: [0; 256],
        };
        table
            .values
            .get_mut(..symbols.len())?
            .copy_from_slice(symbols);
        let (mut code, mut index) = (0_i32, 0_usize);
        for (length, &count) in (1..=16).zip(counts) {
            table.offset[length] = index as i32 - code;
            for &symbol in &symbols[index..index + usize::from(count)] {
                (code < 1 << length).then_some(())?;
                if length <= LOOKAHEAD as usize {
                    let shift = LOOKAHEAD as usize - length;
                    let start = (code as usize) << shift;
                    table.fast[start..start + (1 << shift)]
                        .fill((length << 8 | usize::from(symbol)) as u16);
                }
                let size = usize::from(symbol & 15);
                if size > 0 && length + size <= PAIRED as usize {
                    let shift = PAIRED as usize - length;
                    let start = (code as usize) << shift;
                    for (rest, pair) in table.pairs[start..start + (1 << shift)]
                        .iter_mut()
                        .enumerate()
                    {
                        *pair = extend((rest >> (shift - size)) as i32, size as u32) << 16
                            | i32::from(symbol >> 4) << 8
                            | (length + size) as i32;
                    }
                }
                code += 1;
            }
            index += usize::from(count);
            table.largest[length] = code - 1;
            code <<= 1;
        }
        Some(table)
    }

    pub(super) fn pair(&self, reader: &mut Reader<'_>) -> Option<i32> {
        if reader.count < 32 {
            reader.fill()?;
        }
        let pair = self.pairs[(reader.bits >> (64 - PAIRED)) as usize];
        reader.skip((pair & 31) as u32);
        Some(pair)
    }

    pub(super) fn delta(&self, reader: &mut Reader<'_>) -> Option<i32> {
        match self.pair(reader)? {
            0 => {
                let size = self.unpaired(reader)?;
                reader.value(u32::from(size))
            }
            pair => Some(pair >> 16),
        }
    }

    pub(super) fn unpaired(&self, reader: &mut Reader<'_>) -> Option<u8> {
        let (length, symbol) = self.symbol(reader.bits)?;
        reader.skip(length);
        Some(symbol)
    }

    pub(super) fn decode(&self, reader: &mut Reader<'_>) -> Option<u8> {
        if reader.count < 16 {
            reader.fill()?;
        }
        self.unpaired(reader)
    }

    fn symbol(&self, bits: u64) -> Option<(u32, u8)> {
        let entry = self.fast[(bits >> (64 - LOOKAHEAD)) as usize];
        if entry != 0 {
            return Some((u32::from(entry >> 8), entry as u8));
        }
        let length = (LOOKAHEAD as usize + 1..=16)
            .find(|&length| (bits >> (64 - length)) as i32 <= self.largest[length])?;
        let code = (bits >> (64 - length)) as i32;
        let symbol = *self.values.get((code + self.offset[length]) as usize)?;
        Some((length as u32, symbol))
    }
}
