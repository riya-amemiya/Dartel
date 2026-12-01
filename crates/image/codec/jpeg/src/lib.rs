use std::array;
use std::num::Wrapping;

use dartel_image::Image;

const UNZIG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];
const LOOKAHEAD: u32 = 9;
const PAIRED: u32 = 10;

struct Table {
    fast: [u16; 1 << LOOKAHEAD],
    pairs: [i32; 1 << PAIRED],
    largest: [i32; 17],
    offset: [i32; 17],
    values: [u8; 256],
}

impl Table {
    fn new(counts: &[u8; 16], symbols: &[u8], dc: bool) -> Option<Table> {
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

    fn pair(&self, reader: &mut Reader<'_>) -> Option<i32> {
        if reader.count < 32 {
            reader.fill()?;
        }
        let pair = self.pairs[(reader.bits >> (64 - PAIRED)) as usize];
        reader.skip((pair & 31) as u32);
        Some(pair)
    }

    fn delta(&self, reader: &mut Reader<'_>) -> Option<i32> {
        match self.pair(reader)? {
            0 => {
                let size = self.unpaired(reader)?;
                reader.value(u32::from(size))
            }
            pair => Some(pair >> 16),
        }
    }

    fn unpaired(&self, reader: &mut Reader<'_>) -> Option<u8> {
        let (length, symbol) = self.symbol(reader.bits)?;
        reader.skip(length);
        Some(symbol)
    }

    fn decode(&self, reader: &mut Reader<'_>) -> Option<u8> {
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

struct Reader<'a> {
    data: &'a [u8],
    end: usize,
    clean: Vec<u8>,
    length: usize,
    at: usize,
    bits: u64,
    count: u32,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], start: usize) -> Reader<'a> {
        let mut reader = Reader {
            data,
            end: start,
            clean: Vec::new(),
            length: 0,
            at: 0,
            bits: 0,
            count: 0,
        };
        reader.begin(start);
        reader
    }

    fn begin(&mut self, mut start: usize) {
        self.clean.clear();
        loop {
            let rest = self.data.get(start..).unwrap_or_default();
            let words = rest
                .as_chunks::<8>()
                .0
                .iter()
                .take_while(|&&word| {
                    let word = u64::from_ne_bytes(word);
                    (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080 == 0
                })
                .count();
            let run = 8 * words
                + rest[8 * words..]
                    .iter()
                    .take_while(|&&byte| byte != 0xFF)
                    .count();
            self.clean.extend_from_slice(&rest[..run]);
            start += run;
            if !matches!(rest[run..], [0xFF, 0, ..]) {
                break;
            }
            self.clean.push(0xFF);
            start += 2;
        }
        self.end = start;
        self.length = self.clean.len();
        self.clean.extend_from_slice(&[0; 16]);
        (self.at, self.bits, self.count) = (0, 0, 0);
    }

    fn intact(&self) -> Option<()> {
        (8 * self.at <= 8 * self.length + self.count as usize).then_some(())
    }

    fn fill(&mut self) -> Option<()> {
        let word = self.clean.get(self.at..)?.first_chunk::<8>()?;
        self.bits |= u64::from_be_bytes(*word) >> self.count;
        self.at += (63 - self.count as usize) / 8;
        self.count |= 0x38;
        Some(())
    }

    fn skip(&mut self, length: u32) {
        self.bits <<= length;
        self.count -= length;
    }

    fn take(&mut self, length: u32) -> Option<u32> {
        if self.count < length {
            self.fill()?;
        }
        let value = (self.bits >> 1 >> (63 - length)) as u32;
        self.skip(length);
        Some(value)
    }

    fn bit(&mut self) -> Option<bool> {
        self.take(1).map(|bit| bit == 1)
    }

    fn value(&mut self, size: u32) -> Option<i32> {
        Some(extend(self.take(size)? as i32, size))
    }

    fn restart(&mut self, index: usize) -> Option<()> {
        self.intact()?;
        let rest = self.data.get(self.end..).unwrap_or_default();
        let fills = rest.iter().take_while(|&&byte| byte == 0xFF).count();
        (fills > 0 && rest.get(fills).map(|&byte| usize::from(byte)) == Some(0xD0 + index))
            .then_some(())?;
        self.begin(self.end + fills + 1);
        Some(())
    }

    fn finish(&self) -> Option<usize> {
        self.intact().map(|()| self.end)
    }
}

fn extend(raw: i32, size: u32) -> i32 {
    raw + ((raw - ((1 << size) >> 1)) >> 31 & (1 - (1 << size)))
}

#[derive(Clone, Copy)]
struct Band {
    start: usize,
    end: usize,
    low: u32,
}

struct Run<'a> {
    reader: Reader<'a>,
    predictions: Vec<i32>,
    skipped: u32,
}

impl Run<'_> {
    fn restart(&mut self, index: usize) -> Option<()> {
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

    fn sequential(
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

    fn dc_first(
        &mut self,
        table: &Table,
        slot: usize,
        low: u32,
        block: &mut [i16; 64],
    ) -> Option<()> {
        block[0] = self.difference(table, slot)?.wrapping_shl(low) as i16;
        Some(())
    }

    fn dc_refine(&mut self, low: u32, block: &mut [i16; 64]) -> Option<()> {
        block[0] |= i16::from(self.reader.bit()?) << low;
        Some(())
    }

    fn ac_first(&mut self, table: &Table, band: Band, block: &mut [i16; 64]) -> Option<()> {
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

    fn ac_refine(&mut self, table: &Table, band: Band, block: &mut [i16; 64]) -> Option<()> {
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

struct Part {
    id: u8,
    across: usize,
    down: usize,
    quant: usize,
    width: usize,
    height: usize,
    columns: usize,
    rows: usize,
}

struct Frame {
    width: usize,
    height: usize,
    progressive: bool,
    across: usize,
    down: usize,
    columns: usize,
    rows: usize,
    parts: Vec<Part>,
}

impl Frame {
    fn parse(marker: u8, payload: &[u8], side: u32) -> Option<Frame> {
        let (&[8, h0, h1, w0, w1, count], rest) = payload.split_first_chunk::<6>()? else {
            return None;
        };
        let height = usize::from(u16::from_be_bytes([h0, h1]));
        let width = usize::from(u16::from_be_bytes([w0, w1]));
        let sides = 1..=side as usize;
        (sides.contains(&width)
            && sides.contains(&height)
            && matches!(count, 1 | 3 | 4)
            && rest.len() == 3 * usize::from(count))
        .then_some(())?;
        let factors = rest
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[id, sampling, quant]| {
                let (across, down) = (usize::from(sampling >> 4), usize::from(sampling & 15));
                ((1..=4).contains(&across) && (1..=4).contains(&down) && quant < 4).then_some((
                    id,
                    across,
                    down,
                    usize::from(quant),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let across = factors.iter().fold(1, |most, factor| most.max(factor.1));
        let down = factors.iter().fold(1, |most, factor| most.max(factor.2));
        let (columns, rows) = (width.div_ceil(8 * across), height.div_ceil(8 * down));
        Some(Frame {
            width,
            height,
            progressive: marker == 0xC2,
            across,
            down,
            columns,
            rows,
            parts: factors
                .into_iter()
                .map(|(id, h, v, quant)| Part {
                    id,
                    across: h,
                    down: v,
                    quant,
                    width: (width * h).div_ceil(across),
                    height: (height * v).div_ceil(down),
                    columns: columns * h,
                    rows: rows * v,
                })
                .collect(),
        })
    }

    fn walk<'a>(
        &self,
        run: &mut Run<'a>,
        members: &[Member],
        interval: usize,
        mut visit: impl FnMut(&mut Run<'a>, usize, usize, usize) -> Option<()>,
    ) -> Option<()> {
        let parts: Vec<&Part> = members
            .iter()
            .map(|member| &self.parts[member.part])
            .collect();
        let (columns, rows) = match parts.as_slice() {
            [part] => (part.width.div_ceil(8), part.height.div_ceil(8)),
            _ => (self.columns, self.rows),
        };
        for index in 0..columns * rows {
            if index != 0 && index.checked_rem(interval) == Some(0) {
                run.restart((index / interval - 1) % 8)?;
            }
            let (x, y) = (index % columns, index / columns);
            if parts.len() == 1 {
                visit(run, 0, x, y)?;
                continue;
            }
            for (slot, part) in parts.iter().enumerate() {
                for row in 0..part.down {
                    for column in 0..part.across {
                        visit(run, slot, x * part.across + column, y * part.down + row)?;
                    }
                }
            }
        }
        Some(())
    }
}

struct Member {
    part: usize,
    dc: usize,
    ac: usize,
}

#[derive(Default)]
struct Tables {
    dc: [Option<Table>; 4],
    ac: [Option<Table>; 4],
    quant: [Option<[u16; 64]>; 4],
    interval: usize,
}

impl Tables {
    fn huffman(&mut self, mut rest: &[u8]) -> Option<()> {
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

    fn quantization(&mut self, mut rest: &[u8]) -> Option<()> {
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

struct Output {
    lines: Vec<Line>,
    pixels: Vec<u8>,
}

impl Output {
    fn emit(&mut self, frame: &Frame, bands: &[Vec<u8>], band: usize, space: Space) {
        let (tall, width) = (8 * frame.down, 4 * frame.width);
        for y in band * tall..((band + 1) * tall).min(frame.height) {
            let mut rows: [&[u8]; 4] = [&[]; 4];
            for ((row, line), ring) in rows.iter_mut().zip(&mut self.lines).zip(bands) {
                *row = line.row(ring, y);
            }
            convert(
                space,
                rows,
                self.pixels[y * width..][..width].as_chunks_mut::<4>().0,
            );
        }
    }
}

struct Decoder {
    frame: Frame,
    bands: Vec<Vec<u8>>,
    blocks: Vec<Vec<[i16; 64]>>,
    quants: Vec<[u16; 64]>,
    filled: Vec<bool>,
    output: Output,
    stream: bool,
    streamed: Option<Space>,
    scanned: bool,
}

impl Decoder {
    fn new(frame: Frame, stream: bool) -> Decoder {
        let bands = frame
            .parts
            .iter()
            .map(|part| vec![0; 3 * 64 * part.down * part.columns])
            .collect();
        let blocks = frame
            .parts
            .iter()
            .map(|part| vec![[0; 64]; usize::from(frame.progressive) * part.columns * part.rows])
            .collect();
        let output = Output {
            lines: frame
                .parts
                .iter()
                .map(|part| Line::new(&frame, part))
                .collect(),
            pixels: vec![0; frame.width * frame.height * 4],
        };
        Decoder {
            quants: vec![[0; 64]; frame.parts.len()],
            filled: vec![false; frame.parts.len()],
            frame,
            bands,
            blocks,
            output,
            stream,
            streamed: None,
            scanned: false,
        }
    }

    fn scan(
        &mut self,
        tables: &Tables,
        header: &[u8],
        data: &[u8],
        start: usize,
        space: Space,
    ) -> Option<usize> {
        let (&count, rest) = header.split_first()?;
        let (selectors, tail) = rest.split_at_checked(2 * usize::from(count))?;
        let &[start_band, end_band, approximation] = tail else {
            return None;
        };
        let members = selectors
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[id, kinds]| {
                Some(Member {
                    part: self.frame.parts.iter().position(|part| part.id == id)?,
                    dc: usize::from(kinds >> 4),
                    ac: usize::from(kinds & 15),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        for member in &members {
            self.quants[member.part] = tables.quant[self.frame.parts[member.part].quant]?;
        }
        let dcs: Vec<Option<&Table>> = members
            .iter()
            .map(|member| tables.dc.get(member.dc)?.as_ref())
            .collect();
        let acs: Vec<Option<&Table>> = members
            .iter()
            .map(|member| tables.ac.get(member.ac)?.as_ref())
            .collect();
        let (high, low) = (approximation >> 4, approximation & 15);
        let band = Band {
            start: usize::from(start_band),
            end: usize::from(end_band),
            low: u32::from(low),
        };
        let mut run = Run {
            reader: Reader::new(data, start),
            predictions: vec![0; members.len()],
            skipped: 0,
        };
        let interval = tables.interval;
        let whole = members.len() == self.frame.parts.len()
            && (0..members.len()).all(|part| members.iter().any(|member| member.part == part));
        if self.frame.progressive {
            let (frame, blocks) = (&self.frame, &mut self.blocks);
            let fits = if band.start == 0 {
                band.end == 0
            } else {
                band.start <= band.end && band.end < 64 && members.len() == 1
            };
            (fits && (high == 0 || low + 1 == high) && low <= 13).then_some(())?;
            let cell =
                |slot: usize, x: usize, y: usize| y * frame.parts[members[slot].part].columns + x;
            match (band.start, high) {
                (0, 0) => frame.walk(&mut run, &members, interval, |run, slot, x, y| {
                    let block = &mut blocks[members[slot].part][cell(slot, x, y)];
                    run.dc_first(dcs[slot]?, slot, band.low, block)
                }),
                (0, _) => frame.walk(&mut run, &members, interval, |run, slot, x, y| {
                    run.dc_refine(band.low, &mut blocks[members[slot].part][cell(slot, x, y)])
                }),
                (_, 0) => frame.walk(&mut run, &members, interval, |run, slot, x, y| {
                    let block = &mut blocks[members[slot].part][cell(slot, x, y)];
                    run.ac_first(acs[slot]?, band, block)
                }),
                _ => frame.walk(&mut run, &members, interval, |run, slot, x, y| {
                    let block = &mut blocks[members[slot].part][cell(slot, x, y)];
                    run.ac_refine(acs[slot]?, band, block)
                }),
            }?;
        } else if self.stream && !self.scanned && whole {
            let pairs = dcs
                .iter()
                .zip(&acs)
                .map(|(&dc, &ac)| Some([dc?, ac?]))
                .collect::<Option<Vec<_>>>()?;
            self.streamed = Some(space);
            self.flow(&mut run, &members, &pairs, interval, space)?;
        } else {
            let (frame, blocks) = (&self.frame, &mut self.blocks);
            for (blocks, part) in blocks.iter_mut().zip(&frame.parts) {
                if blocks.is_empty() {
                    *blocks = vec![[0; 64]; part.columns * part.rows];
                }
            }
            let mut block = [0; 64];
            frame.walk(&mut run, &members, interval, |run, slot, x, y| {
                let part = members[slot].part;
                run.sequential([dcs[slot]?, acs[slot]?], slot, &[1; 64], &mut block)?;
                blocks[part][y * frame.parts[part].columns + x] = block.map(|value| value as i16);
                block = [0; 64];
                Some(())
            })?;
            for member in &members {
                self.filled[member.part] = true;
            }
        }
        self.scanned = true;
        run.reader.finish()
    }

    fn flow(
        &mut self,
        run: &mut Run<'_>,
        members: &[Member],
        pairs: &[[&Table; 2]],
        interval: usize,
        space: Space,
    ) -> Option<()> {
        let frame = &self.frame;
        let single = members.len() == 1;
        let (columns, rows) = match members {
            [member] => {
                let part = &frame.parts[member.part];
                (part.width.div_ceil(8), part.height.div_ceil(8))
            }
            _ => (frame.columns, frame.rows),
        };
        let mut block = [0; 64];
        let mut index = 0_usize;
        for band in 0..frame.rows {
            let lines = if single {
                band * frame.down..((band + 1) * frame.down).min(rows)
            } else {
                band..band + 1
            };
            for y in lines {
                for x in 0..columns {
                    if index != 0 && index.checked_rem(interval) == Some(0) {
                        run.restart((index / interval - 1) % 8)?;
                    }
                    index += 1;
                    for (slot, (member, &tables)) in members.iter().zip(pairs).enumerate() {
                        let part = &frame.parts[member.part];
                        let stride = part.columns * 8;
                        let (across, down, top) = if single {
                            (1, 1, y - band * part.down)
                        } else {
                            (part.across, part.down, 0)
                        };
                        for row in 0..down {
                            for column in 0..across {
                                let last = run.sequential(
                                    tables,
                                    slot,
                                    &self.quants[member.part],
                                    &mut block,
                                )?;
                                let at = (band % 3 * 8 * part.down + 8 * (top + row)) * stride
                                    + 8 * (x * across + column);
                                idct(&block, last, &mut self.bands[member.part][at..], stride);
                                block = [0; 64];
                            }
                        }
                    }
                }
            }
            if band > 0 {
                self.output.emit(frame, &self.bands, band - 1, space);
            }
        }
        self.output.emit(frame, &self.bands, frame.rows - 1, space);
        Some(())
    }

    fn finish(mut self, space: Space) -> Option<Image> {
        self.scanned.then_some(())?;
        let frame = &self.frame;
        if self.streamed.is_none() {
            for band in 0..frame.rows {
                for ((((part, ring), blocks), quant), &filled) in frame
                    .parts
                    .iter()
                    .zip(&mut self.bands)
                    .zip(&self.blocks)
                    .zip(&self.quants)
                    .zip(&self.filled)
                {
                    let (stride, count) = (part.columns * 8, part.down * part.columns);
                    let top = band % 3 * 8 * part.down * stride;
                    if !frame.progressive && !filled {
                        ring[top..top + 8 * part.down * stride].fill(0);
                        continue;
                    }
                    for (index, coefficients) in blocks[band * count..][..count].iter().enumerate()
                    {
                        let (x, y) = (index % part.columns, index / part.columns);
                        let block =
                            array::from_fn(|k| i32::from(coefficients[k]) * i32::from(quant[k]));
                        let last = UNZIG
                            .iter()
                            .rposition(|&position| coefficients[position] != 0)
                            .unwrap_or(0);
                        idct(
                            &block,
                            last,
                            &mut ring[top + y * 8 * stride + x * 8..],
                            stride,
                        );
                    }
                }
                if band > 0 {
                    self.output.emit(frame, &self.bands, band - 1, space);
                }
            }
            self.output.emit(frame, &self.bands, frame.rows - 1, space);
        }
        Some(Image {
            width: frame.width as u32,
            height: frame.height as u32,
            pixels: self.output.pixels,
        })
    }
}

fn pass(x: [Wrapping<i32>; 8]) -> [Wrapping<i32>; 8] {
    let z1 = (x[2] + x[6]) * Wrapping(4433);
    let even2 = z1 - x[6] * Wrapping(15_137);
    let even3 = z1 + x[2] * Wrapping(6270);
    let (even0, even1) = ((x[0] + x[4]) << 13, (x[0] - x[4]) << 13);
    let (t10, t13, t11, t12) = (even0 + even3, even0 - even3, even1 + even2, even1 - even2);
    let (o0, o1, o2, o3) = (x[7], x[5], x[3], x[1]);
    let z5 = (o0 + o1 + o2 + o3) * Wrapping(9633);
    let z1 = (o0 + o3) * Wrapping(-7373);
    let z2 = (o1 + o2) * Wrapping(-20_995);
    let z3 = (o0 + o2) * Wrapping(-16_069) + z5;
    let z4 = (o1 + o3) * Wrapping(-3196) + z5;
    let p0 = o0 * Wrapping(2446) + z1 + z3;
    let p1 = o1 * Wrapping(16_819) + z2 + z4;
    let p2 = o2 * Wrapping(25_172) + z2 + z3;
    let p3 = o3 * Wrapping(12_299) + z1 + z4;
    [
        t10 + p3,
        t11 + p2,
        t12 + p1,
        t13 + p0,
        t13 - p0,
        t12 - p1,
        t11 - p2,
        t10 - p3,
    ]
}

#[inline]
fn narrow(x: [i16; 8]) -> [Wrapping<i32>; 8] {
    let product = |value: i16, factor: i32| Wrapping(i32::from(value) * factor);
    let even2 = product(x[2], 4433) + product(x[6], -10_704);
    let even3 = product(x[2], 10_703) + product(x[6], 4433);
    let even0 = (product(x[0], 1) + product(x[4], 1)) << 13;
    let even1 = (product(x[0], 1) - product(x[4], 1)) << 13;
    let (t10, t13, t11, t12) = (even0 + even3, even0 - even3, even1 + even2, even1 - even2);
    let (o0, o1, o2, o3) = (x[7], x[5], x[3], x[1]);
    let p0 = product(o0, -11_363) + product(o1, 9633) + product(o2, -6436) + product(o3, 2260);
    let p1 = product(o0, 9633) + product(o1, 2261) + product(o2, -11_362) + product(o3, 6437);
    let p2 = product(o0, -6436) + product(o1, -11_362) + product(o2, -2259) + product(o3, 9633);
    let p3 = product(o0, 2260) + product(o1, 6437) + product(o2, 9633) + product(o3, 11_363);
    [
        t10 + p3,
        t11 + p2,
        t12 + p1,
        t13 + p0,
        t13 - p0,
        t12 - p1,
        t11 - p2,
        t10 - p3,
    ]
}

fn fits(values: &[i32]) -> bool {
    values.iter().fold(0, |any, &value| {
        any | (value.wrapping_add(0x8000) as u32 >> 16)
    }) == 0
}

fn rows(space: &[[Wrapping<i32>; 8]; 8], out: &mut [u8], stride: usize) {
    for (row, input) in space.iter().enumerate() {
        let line = &mut out[row * stride..][..8];
        for (sample, value) in line.iter_mut().zip(pass(*input)) {
            *sample = (((value + Wrapping(1 << 17)) >> 18).0 + 128).clamp(0, 255) as u8;
        }
    }
}

fn idct(block: &[i32; 64], last: usize, out: &mut [u8], stride: usize) {
    if last == 0 {
        let value = (((block[0] + 4) >> 3) + 128).clamp(0, 255) as u8;
        for line in out.chunks_mut(stride).take(8) {
            line[..8].fill(value);
        }
        return;
    }
    let lines = block.as_chunks::<8>().0;
    if !fits(block) {
        let mut space = [[Wrapping(0); 8]; 8];
        for column in 0..8 {
            let input: [Wrapping<i32>; 8] = array::from_fn(|row| Wrapping(lines[row][column]));
            let output = if input[1..].iter().fold(0, |any, value| any | value.0) == 0 {
                [input[0] << 2; 8]
            } else {
                pass(input).map(|value| (value + Wrapping(1 << 10)) >> 11)
            };
            for (line, value) in space.iter_mut().zip(output) {
                line[column] = value;
            }
        }
        return rows(&space, out, stride);
    }
    if last < 10 {
        inverse::<4>(lines, out, stride);
    } else {
        inverse::<8>(lines, out, stride);
    }
}

fn inverse<const SIDE: usize>(lines: &[[i32; 8]], out: &mut [u8], stride: usize) {
    let mut space = [[0; 8]; 8];
    for column in 0..SIDE {
        let output = narrow(array::from_fn(|row| {
            if row < SIDE {
                lines[row][column] as i16
            } else {
                0
            }
        }));
        for (line, value) in space.iter_mut().zip(output) {
            line[column] = ((value + Wrapping(1 << 10)) >> 11).0;
        }
    }
    if !fits(space.as_flattened()) {
        return rows(&space.map(|line| line.map(Wrapping)), out, stride);
    }
    let mut samples = [[0; 8]; 8];
    for row in 0..8 {
        let output = narrow(array::from_fn(|column| {
            if column < SIDE {
                space[row][column] as i16
            } else {
                0
            }
        }));
        for (line, value) in samples.iter_mut().zip(output) {
            line[row] = (((value + Wrapping(1 << 17)) >> 18).0 + 128).clamp(0, 255) as u8;
        }
    }
    for row in 0..8 {
        let line = &mut out[row * stride..][..8];
        for (sample, column) in line.iter_mut().zip(&samples) {
            *sample = column[row];
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Space {
    Gray,
    Ycc,
    Rgb,
    Cmyk,
    Ycck,
}

impl Space {
    fn new(count: usize, adobe: Option<u8>, jfif: bool) -> Space {
        match (count, adobe) {
            (1, _) => Space::Gray,
            (3, Some(0)) if !jfif => Space::Rgb,
            (3, _) => Space::Ycc,
            (_, Some(0) | None) => Space::Cmyk,
            _ => Space::Ycck,
        }
    }
}

enum Fill {
    Copy,
    Wide,
    Tall,
    Both,
    Block(Vec<usize>),
}

struct Line {
    fill: Fill,
    stride: usize,
    width: usize,
    height: usize,
    down: usize,
    tallest: usize,
    out: Vec<u8>,
    sums: Vec<u16>,
}

impl Line {
    fn new(frame: &Frame, part: &Part) -> Line {
        let integral =
            frame.across.is_multiple_of(part.across) && frame.down.is_multiple_of(part.down);
        let fill = match (
            integral,
            frame.across / part.across,
            frame.down / part.down,
            part.width > 2,
        ) {
            (true, 1, 1, _) => Fill::Copy,
            (true, 2, 1, true) => Fill::Wide,
            (true, 1, 2, _) => Fill::Tall,
            (true, 2, 2, true) => Fill::Both,
            _ => Fill::Block(
                (0..frame.width)
                    .map(|x| x * part.across / frame.across)
                    .collect(),
            ),
        };
        Line {
            fill,
            stride: part.columns * 8,
            width: part.width,
            height: part.height,
            down: part.down,
            tallest: frame.down,
            out: vec![0; (2 * part.width).max(frame.width)],
            sums: vec![0; part.width],
        }
    }

    fn row<'a>(&'a mut self, ring: &'a [u8], y: usize) -> &'a [u8] {
        let (stride, width, tall) = (self.stride, self.width, 8 * self.down);
        let source = |row: usize| &ring[(row / tall % 3 * tall + row % tall) * stride..][..width];
        let near = y / 2;
        let (far, upper) = if y.is_multiple_of(2) {
            (near.saturating_sub(1), true)
        } else {
            ((near + 1).min(self.height - 1), false)
        };
        match &self.fill {
            Fill::Copy => return source(y),
            Fill::Wide => wide(source(y), &mut self.out),
            Fill::Tall => {
                let bias = if upper { 1 } else { 2 };
                for ((out, &near), &far) in self.out.iter_mut().zip(source(near)).zip(source(far)) {
                    *out = ((3 * u16::from(near) + u16::from(far) + bias) >> 2) as u8;
                }
            }
            Fill::Both => {
                for ((sum, &near), &far) in self.sums.iter_mut().zip(source(near)).zip(source(far))
                {
                    *sum = 3 * u16::from(near) + u16::from(far);
                }
                both(&self.sums, &mut self.out);
            }
            Fill::Block(columns) => {
                let line = source(y * self.down / self.tallest);
                for (out, &column) in self.out.iter_mut().zip(columns) {
                    *out = line[column];
                }
            }
        }
        &self.out
    }
}

fn wide(line: &[u8], out: &mut [u8]) {
    let sample = |index: usize| u16::from(line[index]);
    let last = line.len() - 1;
    out[0] = line[0];
    out[1] = ((3 * sample(0) + sample(1) + 2) >> 2) as u8;
    for (pair, window) in out[2..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(line.windows(3))
    {
        let this = 3 * u16::from(window[1]);
        pair[0] = ((this + u16::from(window[0]) + 1) >> 2) as u8;
        pair[1] = ((this + u16::from(window[2]) + 2) >> 2) as u8;
    }
    out[2 * last] = ((3 * sample(last) + sample(last - 1) + 1) >> 2) as u8;
    out[2 * last + 1] = line[last];
}

fn both(sums: &[u16], out: &mut [u8]) {
    let last = sums.len() - 1;
    out[0] = ((4 * sums[0] + 8) >> 4) as u8;
    out[1] = ((3 * sums[0] + sums[1] + 7) >> 4) as u8;
    for (pair, window) in out[2..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(sums.windows(3))
    {
        let this = 3 * window[1];
        pair[0] = ((this + window[0] + 8) >> 4) as u8;
        pair[1] = ((this + window[2] + 7) >> 4) as u8;
    }
    out[2 * last] = ((3 * sums[last] + sums[last - 1] + 8) >> 4) as u8;
    out[2 * last + 1] = ((4 * sums[last] + 7) >> 4) as u8;
}

fn high(value: i16, factor: i16) -> i16 {
    ((i32::from(value) * i32::from(factor)) >> 16) as i16
}

fn ycc(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let (y, cb, cr) = (i16::from(y), i16::from(cb) - 128, i16::from(cr) - 128);
    [
        y + cr + ((high(cr << 2, 26_345) + 2) >> 2),
        y - cr + ((i32::from(cb) * -22_554 + i32::from(cr) * 18_734 + 32_768) >> 16) as i16,
        y + 2 * cb + ((high(cb << 2, -14_942) + 2) >> 2),
    ]
    .map(|value| value.clamp(0, 255) as u8)
}

fn ink(color: u8, black: u8) -> u8 {
    ((u32::from(color) * u32::from(black) + 127) / 255) as u8
}

fn convert(space: Space, [first, second, third, fourth]: [&[u8]; 4], out: &mut [[u8; 4]]) {
    let colors = first.iter().zip(second).zip(third);
    match space {
        Space::Gray => {
            for (pixel, &gray) in out.iter_mut().zip(first) {
                *pixel = [gray, gray, gray, 255];
            }
        }
        Space::Rgb => {
            for (pixel, ((&red, &green), &blue)) in out.iter_mut().zip(colors) {
                *pixel = [red, green, blue, 255];
            }
        }
        Space::Ycc => {
            for (pixel, ((&y, &cb), &cr)) in out.iter_mut().zip(colors) {
                let [red, green, blue] = ycc(y, cb, cr);
                *pixel = [red, green, blue, 255];
            }
        }
        Space::Cmyk => {
            for (pixel, (((&cyan, &magenta), &yellow), &black)) in
                out.iter_mut().zip(colors.zip(fourth))
            {
                *pixel = [
                    ink(cyan, black),
                    ink(magenta, black),
                    ink(yellow, black),
                    255,
                ];
            }
        }
        Space::Ycck => {
            for (pixel, (((&y, &cb), &cr), &black)) in out.iter_mut().zip(colors.zip(fourth)) {
                let [red, green, blue] = ycc(y, cb, cr);
                *pixel = [
                    ink(255 - red, black),
                    ink(255 - green, black),
                    ink(255 - blue, black),
                    255,
                ];
            }
        }
    }
}

fn orient(mut image: Image, turn: u8) -> Image {
    let (width, height) = (image.width as isize, image.height as isize);
    let source = image.pixels.as_chunks_mut::<4>().0;
    let (start, across, down) = match turn {
        2 => {
            for line in source.chunks_exact_mut(width as usize) {
                line.reverse();
            }
            return image;
        }
        3 => {
            source.reverse();
            return image;
        }
        4 => {
            let (upper, lower) = source.split_at_mut((height / 2 * width) as usize);
            for (top, bottom) in upper
                .chunks_exact_mut(width as usize)
                .zip(lower.rchunks_exact_mut(width as usize))
            {
                top.swap_with_slice(bottom);
            }
            return image;
        }
        5 => (0, width, 1),
        6 => ((height - 1) * width, -width, 1),
        7 => (width * height - 1, -width, -1),
        8 => (width - 1, width, -1),
        _ => return image,
    };
    let mut pixels = vec![0; image.pixels.len()];
    let source = image.pixels.as_chunks::<4>().0;
    for (y, line) in pixels
        .as_chunks_mut::<4>()
        .0
        .chunks_exact_mut(height as usize)
        .enumerate()
    {
        let first = start + y as isize * down;
        for (x, pixel) in line.iter_mut().enumerate() {
            *pixel = source[(first + x as isize * across) as usize];
        }
    }
    Image {
        width: image.height,
        height: image.width,
        pixels,
    }
}

fn exif(payload: &[u8]) -> Option<u8> {
    let tiff = payload.strip_prefix(b"Exif\0\0")?;
    let big = match tiff.get(..4)? {
        b"MM\0*" => true,
        b"II*\0" => false,
        _ => return None,
    };
    let read = |at: usize, length: usize| {
        let bytes = tiff.get(at..at + length)?;
        let join = |value: usize, &byte: &u8| value << 8 | usize::from(byte);
        Some(if big {
            bytes.iter().fold(0, join)
        } else {
            bytes.iter().rev().fold(0, join)
        })
    };
    let directory = read(4, 4)?;
    (0..read(directory, 2)?)
        .map(|entry| directory + 2 + 12 * entry)
        .find(|&entry| read(entry, 2) == Some(0x0112))
        .and_then(|entry| read(entry + 8, 2))
        .filter(|turn| (1..=8).contains(turn))
        .map(|turn| turn as u8)
}

fn transform(payload: &[u8]) -> Option<u8> {
    payload.strip_prefix(b"Adobe")?.get(6).copied()
}

fn interval(payload: &[u8]) -> Option<usize> {
    let &[high, low] = payload else {
        return None;
    };
    Some(usize::from(u16::from_be_bytes([high, low])))
}

fn segment(data: &[u8], at: usize) -> Option<(u8, &[u8], usize)> {
    let rest = data.get(at..).unwrap_or_default();
    let fills = rest.iter().take_while(|&&byte| byte == 0xFF).count();
    let &marker = rest.get(fills).filter(|_| fills > 0)?;
    let body = at + fills + 1;
    if matches!(marker, 0xD8 | 0xD9) {
        return Some((marker, &[], body));
    }
    let (length, _) = data
        .get(body..)
        .unwrap_or_default()
        .split_first_chunk::<2>()?;
    let end = body + usize::from(u16::from_be_bytes(*length));
    Some((marker, data.get(body + 2..end)?, end))
}

fn rejected(marker: u8) -> bool {
    matches!(marker, 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF)
}

#[must_use]
pub fn size(data: &[u8]) -> Option<[u32; 2]> {
    data.starts_with(&[0xFF, 0xD8]).then_some(())?;
    let (mut at, mut turn) = (2, 1);
    loop {
        let (marker, payload, next) = segment(data, at)?;
        match marker {
            0xC0..=0xC2 => {
                let frame = Frame::parse(marker, payload, u32::MAX)?;
                let [width, height] = [frame.width as u32, frame.height as u32];
                return Some(if turn >= 5 {
                    [height, width]
                } else {
                    [width, height]
                });
            }
            0xE1 => turn = exif(payload).unwrap_or(turn),
            marker if matches!(marker, 0xD9 | 0xDA) || rejected(marker) => return None,
            _ => {}
        }
        at = next;
    }
}

#[must_use]
pub fn decode(data: &[u8], side: u32) -> Option<Image> {
    read(data, side, true)
}

fn read(data: &[u8], side: u32, stream: bool) -> Option<Image> {
    data.starts_with(&[0xFF, 0xD8]).then_some(())?;
    let (mut at, mut turn, mut adobe, mut jfif) = (2, 1, None, false);
    let (mut tables, mut decoder) = (Tables::default(), None);
    loop {
        let (marker, payload, next) = segment(data, at)?;
        at = next;
        match marker {
            0xC0..=0xC2 if decoder.is_none() => {
                decoder = Some(Decoder::new(Frame::parse(marker, payload, side)?, stream));
            }
            0xC4 => tables.huffman(payload)?,
            0xD9 => break,
            0xDA => {
                let decoder = decoder.as_mut()?;
                if decoder.streamed.is_some() {
                    return read(data, side, false);
                }
                let space = Space::new(decoder.frame.parts.len(), adobe, jfif);
                at = decoder.scan(&tables, payload, data, next, space)?;
            }
            0xDB => tables.quantization(payload)?,
            0xDD => tables.interval = interval(payload)?,
            0xE0 => jfif |= payload.starts_with(b"JFIF\0"),
            0xE1 => turn = exif(payload).unwrap_or(turn),
            0xEE => adobe = transform(payload).or(adobe),
            marker if (0xC0..=0xC2).contains(&marker) || rejected(marker) => return None,
            _ => {}
        }
    }
    let decoder = decoder?;
    let space = Space::new(decoder.frame.parts.len(), adobe, jfif);
    if decoder.streamed.is_some_and(|used| used != space) {
        return read(data, side, false);
    }
    Some(orient(decoder.finish(space)?, turn))
}
