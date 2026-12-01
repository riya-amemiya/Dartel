use std::array;

use super::coefficients::{Band, Run, UNZIG};
use super::frame::{Frame, Member};
use super::huffman::Table;
use super::idct::idct;
use super::output::{Output, Space};
use super::reader::Reader;
use super::tables::Tables;
use super::upsample::Line;
use dartel_image::Image;

pub(super) struct Decoder {
    pub(super) frame: Frame,
    bands: Vec<Vec<u8>>,
    blocks: Vec<Vec<[i16; 64]>>,
    quants: Vec<[u16; 64]>,
    filled: Vec<bool>,
    output: Output,
    stream: bool,
    pub(super) streamed: Option<Space>,
    scanned: bool,
}

impl Decoder {
    pub(super) fn new(frame: Frame, stream: bool) -> Decoder {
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

    pub(super) fn scan(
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

    pub(super) fn finish(mut self, space: Space) -> Option<Image> {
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
