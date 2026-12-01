mod boolean;
mod header;
mod modes;
mod reconstruct;
mod residuals;

use dartel_image::Image;

use super::alpha;
use super::filter::{self, Planes, Strength};
use super::predict::{self, DC, WORK};
use super::yuv::Output;
use boolean::Bool;
use reconstruct::reconstruct;
use residuals::residuals;

type Bands = [[[u8; 11]; 3]; 17];

#[derive(Clone, Copy)]
struct Quant {
    luma: [i32; 2],
    second: [i32; 2],
    chroma: [i32; 2],
}

#[derive(Clone, Copy, Default)]
struct Block {
    segment: usize,
    skip: bool,
    small: bool,
    modes: [u8; 16],
    chroma: u8,
}

#[derive(Clone, Copy, Default)]
struct Context {
    luma: [bool; 4],
    chroma: [[bool; 2]; 2],
    dc: bool,
}

impl Context {
    fn clear(&mut self, small: bool) {
        self.luma = [false; 4];
        self.chroma = [[false; 2]; 2];
        self.dc &= small;
    }
}

struct Top {
    luma: Vec<u8>,
    blue: Vec<u8>,
    red: Vec<u8>,
    modes: Vec<u8>,
    contexts: Vec<Context>,
}

struct Frame<'a> {
    width: usize,
    height: usize,
    first: Bool<'a>,
    parts: Vec<Bool<'a>>,
    bands: [Bands; 4],
    skip: Option<u8>,
    tree: Option<[u8; 3]>,
    quants: [Quant; 4],
    strengths: [[Strength; 2]; 4],
    filter: u8,
}

pub(super) fn size(data: &[u8]) -> Option<[u32; 2]> {
    let &[_, _, _, 0x9D, 0x01, 0x2A, w0, w1, h0, h1, ..] = data else {
        return None;
    };
    Some([[w0, w1], [h0, h1]].map(|bytes| u32::from(u16::from_le_bytes(bytes) & 0x3FFF)))
}

impl Frame<'_> {
    fn planes(mut self, output: &mut Output<'_>) -> Option<()> {
        let columns = self.width.div_ceil(16);
        let rows = self.height.div_ceil(16);
        let stride = columns * 16;
        let mut planes = Planes {
            luma: vec![0; stride * rows * 16],
            blue: vec![0; stride / 2 * rows * 8],
            red: vec![0; stride / 2 * rows * 8],
            stride,
        };
        let mut top = Top {
            luma: vec![0; stride],
            blue: vec![0; stride / 2],
            red: vec![0; stride / 2],
            modes: vec![DC; columns * 4],
            contexts: vec![Context::default(); columns],
        };
        let mut blocks = vec![Block::default(); columns];
        let mut strengths = vec![Strength::default(); columns];
        let mut work = [0_u8; WORK];
        let mut coefficients = [0_i16; 384];
        for row in 0..rows {
            let mut left = [DC; 4];
            for (block, modes) in blocks.iter_mut().zip(top.modes.as_chunks_mut::<4>().0) {
                *block = self.block(modes, &mut left);
            }
            if self.first.eof {
                return None;
            }
            let count = self.parts.len();
            let part = &mut self.parts[row & (count - 1)];
            let mut context = Context::default();
            predict::start(&mut work, row > 0);
            for (column, block) in blocks.iter().enumerate() {
                let codes = if block.skip {
                    context.clear(block.small);
                    top.contexts[column].clear(block.small);
                    [0; 24]
                } else {
                    residuals(
                        part,
                        &self.bands,
                        block,
                        &self.quants[block.segment],
                        [&mut top.contexts[column], &mut context],
                        &mut coefficients,
                    )
                };
                if part.eof {
                    return None;
                }
                let strength = self.strengths[block.segment][usize::from(block.small)];
                strengths[column] = Strength {
                    inner: strength.inner || codes.iter().any(|&code| code != 0),
                    ..strength
                };
                if column > 0 {
                    predict::shift(&mut work);
                }
                reconstruct(
                    &mut work,
                    block,
                    &coefficients,
                    codes,
                    [column, row, columns, rows],
                    &mut top,
                    &mut planes,
                );
            }
            if self.filter > 0 {
                filter::row(&mut planes, &strengths, row, self.filter == 1);
            }
            output.rows(
                &planes,
                if row + 1 == rows {
                    self.height
                } else {
                    (row + 1) * 16 - 7
                },
            );
        }
        Some(())
    }
}

pub(super) fn decode(data: &[u8], transparency: Option<&[u8]>, side: u32) -> Option<Image> {
    let frame = Frame::parse(data, side)?;
    let (width, height) = (frame.width, frame.height);
    let opacity = match transparency {
        Some(chunk) => Some(alpha::decode(chunk, width, height)?),
        None => None,
    };
    let mut output = Output::new(width, height, opacity.as_deref());
    frame.planes(&mut output)?;
    Some(Image {
        width: width as u32,
        height: height as u32,
        pixels: output.pixels,
    })
}
