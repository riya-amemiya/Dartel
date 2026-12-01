mod draw;
mod lzw;
mod reader;

use dartel_image::{Animation, Frame, Image, Repeat};

use lzw::Table;
use reader::Reader;

const TABLE: usize = 4096;
const SLACK: usize = 8;

#[derive(Clone, Copy, Default)]
struct Control {
    delay: u16,
    transparent: Option<u8>,
    disposal: u8,
}

#[derive(Clone, Copy)]
enum Disposal {
    Keep,
    Background,
    Previous,
}

fn descriptor(data: &[u8]) -> Option<([u8; 7], &[u8])> {
    let rest = data
        .strip_prefix(b"GIF87a")
        .or_else(|| data.strip_prefix(b"GIF89a"))?;
    let (head, tail) = rest.split_first_chunk::<7>()?;
    Some((*head, tail))
}

pub struct Frames<'a> {
    blocks: Reader<'a>,
    reader: Reader<'a>,
    global: &'a [u8],
    screen: Image,
    repeat: Repeat,
    control: Control,
    disposal: Disposal,
    area: [usize; 4],
    saved: Vec<u8>,
    codes: Vec<u8>,
    buffer: Vec<u8>,
    rows: Vec<usize>,
    table: Table,
}

impl Frames<'_> {
    #[must_use]
    pub fn count(&self) -> usize {
        let mut reader = self.blocks;
        std::iter::from_fn(|| reader.passage())
            .filter(|&image| image)
            .count()
    }

    fn extension(&mut self) -> Option<()> {
        match self.reader.take()? {
            [0xF9] => {
                let &[packed, low, high, index, ..] = self.reader.block()? else {
                    return None;
                };
                self.control = Control {
                    delay: u16::from_le_bytes([low, high]),
                    transparent: (packed & 1 == 1).then_some(index),
                    disposal: packed >> 2 & 7,
                };
            }
            [0xFF] => {
                let named = matches!(self.reader.block()?, b"NETSCAPE2.0" | b"ANIMEXTS1.0");
                loop {
                    match self.reader.block()? {
                        [] => return Some(()),
                        &[1, low, high] if named => {
                            self.repeat = match u16::from_le_bytes([low, high]) {
                                0 => Repeat::Forever,
                                count => Repeat::Times(u32::from(count) + 1),
                            };
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        self.reader.skip()
    }

    fn lines(&mut self) -> impl Iterator<Item = &mut [u8]> {
        let [left, top, right, bottom] = self.area;
        let stride = self.screen.width as usize * 4;
        self.screen
            .pixels
            .chunks_exact_mut(stride)
            .take(bottom)
            .skip(top)
            .map(move |line| &mut line[left * 4..right * 4])
    }

    fn restore(&mut self) {
        match self.disposal {
            Disposal::Keep => {}
            Disposal::Background => self.lines().for_each(|line| line.fill(0)),
            Disposal::Previous => {
                let saved = std::mem::take(&mut self.saved);
                let mut rest = saved.as_slice();
                for line in self.lines() {
                    let (head, tail) = rest.split_at(line.len());
                    line.copy_from_slice(head);
                    rest = tail;
                }
                self.saved = saved;
            }
        }
    }

    fn save(&mut self) {
        let mut saved = std::mem::take(&mut self.saved);
        saved.clear();
        self.lines().for_each(|line| saved.extend_from_slice(line));
        self.saved = saved;
    }

    fn step(&mut self) -> Option<u32> {
        loop {
            match self.reader.take()? {
                [0x21] => self.extension()?,
                [0x2C] => return self.draw(),
                _ => return None,
            }
        }
    }
}

impl Animation for Frames<'_> {
    fn advance(&mut self) -> Option<Frame<'_>> {
        if let Some(delay) = self.step() {
            Some(Frame {
                image: &self.screen,
                delay,
            })
        } else {
            self.reader.rest = &[];
            None
        }
    }

    fn repeat(&self) -> Repeat {
        self.repeat
    }
}

#[must_use]
pub fn size(data: &[u8]) -> Option<[u32; 2]> {
    let ([w0, w1, h0, h1, ..], _) = descriptor(data)?;
    Some([
        u32::from(u16::from_le_bytes([w0, w1])),
        u32::from(u16::from_le_bytes([h0, h1])),
    ])
}

#[must_use]
pub fn frames(data: &[u8], side: u32) -> Option<Frames<'_>> {
    let ([w0, w1, h0, h1, packed, ..], rest) = descriptor(data)?;
    let [width, height] = [[w0, w1], [h0, h1]].map(|pair| u32::from(u16::from_le_bytes(pair)));
    if !(1..=side).contains(&width) || !(1..=side).contains(&height) {
        return None;
    }
    let mut reader = Reader { rest };
    let global = reader.colors(packed)?;
    Some(Frames {
        blocks: reader,
        reader,
        global,
        screen: Image {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        },
        repeat: Repeat::Times(1),
        control: Control::default(),
        disposal: Disposal::Keep,
        area: [0; 4],
        saved: Vec::new(),
        codes: Vec::new(),
        buffer: Vec::new(),
        rows: Vec::new(),
        table: Table {
            starts: vec![0; TABLE],
            links: vec![0; TABLE],
            lengths: vec![0; TABLE],
        },
    })
}

#[must_use]
pub fn decode(data: &[u8], side: u32) -> Option<Image> {
    let mut frames = frames(data, side)?;
    frames.advance()?;
    Some(frames.screen)
}
