mod animation;
mod command;
mod decode;
mod delete;
mod frames;
mod inline;
mod place;
mod relative;
mod store;
mod transmit;

use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::sync::{Arc, Weak};
use std::time::Instant;

use dartel_image::{Image, MAX_SIDE};

pub use decode::{Decode, Decoded};

const QUOTA: usize = 256 << 20;
const MAX_UPLOAD: usize = MAX_SIDE as usize * MAX_SIDE as usize * 4;
const MAX_INFLATED: usize = 64 << 20;
const MAX_SIXEL: usize = 32 << 20;
const DEFAULT_CELL: [u16; 2] = [8, 16];
const DEFAULT_GAP: i64 = 40;
const MISSING_IMAGE: &str = "ENOENT:no image with this id";
const MISSING_FRAME: &str = "ENOENT:no frame with this number";

#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
    pub serial: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub picture: Arc<Picture>,
    pub column: u16,
    pub left: u16,
    pub top: u16,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub cell: [u16; 2],
    pub depth: i32,
    pub image: u32,
    pub(super) placement: u32,
    pub(super) fragile: bool,
}

impl Tile {
    #[must_use]
    pub fn columns(&self) -> Range<usize> {
        let first = usize::from(self.column);
        first
            ..first
                + (usize::from(self.left) + self.width as usize).div_ceil(usize::from(self.cell[0]))
    }

    pub(super) fn slice(&self, columns: Range<usize>) -> Tile {
        let skip = ((columns.start - usize::from(self.column)) * usize::from(self.cell[0])) as u32;
        Tile {
            column: columns.start as u16,
            x: self.x + skip,
            width: (self.width - skip).min((columns.len() * usize::from(self.cell[0])) as u32),
            ..self.clone()
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Command {
    action: u8,
    quiet: u32,
    format: u32,
    medium: u8,
    compression: u8,
    more: bool,
    width: u32,
    height: u32,
    id: u32,
    number: u32,
    placement: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    offset: [u32; 2],
    columns: u32,
    rows: u32,
    stay: bool,
    unicode: bool,
    parent: u32,
    parent_placement: u32,
    shift: [i32; 2],
    delete: u8,
    depth: i32,
    size: u32,
    start: u32,
}

#[derive(Clone, Debug)]
struct Spot {
    picture: Arc<Picture>,
    left: u32,
    top: u32,
    rows: u32,
    image: u32,
    placement: u32,
    fragile: bool,
    depth: i32,
    cell: [u16; 2],
}

#[derive(Clone, Debug)]
struct Virtual {
    image: u32,
    placement: u32,
    picture: Arc<Picture>,
    depth: i32,
    cell: [u16; 2],
}

#[derive(Clone, Debug)]
struct Relative {
    spot: Spot,
    parent: u64,
    shift: [i32; 2],
    alternate: bool,
}

#[derive(Clone, Debug)]
struct Showing {
    picture: Weak<Picture>,
    source: [u32; 4],
    inner: [u32; 2],
    area: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Play {
    Stopped,
    Loading,
    Running,
}

#[derive(Clone, Debug)]
struct Frame {
    image: Arc<Image>,
    gap: i64,
}

#[derive(Clone, Debug)]
struct Animation {
    frames: Vec<Frame>,
    root_gap: i64,
    current: usize,
    play: Play,
    loops: u32,
    played: u32,
    shown: Option<Instant>,
    stale: bool,
}

#[derive(Clone, Copy, Debug)]
enum Length {
    Auto,
    Cells(u32),
    Pixels(u32),
    Percent(u32),
}

#[derive(Clone, Copy, Debug)]
struct Arguments {
    inline: bool,
    width: Length,
    height: Length,
    keep_ratio: bool,
}

#[derive(Clone, Copy, Debug)]
enum Gather {
    Sixel(bool),
    Multipart(Arguments),
}

#[derive(Clone, Debug)]
pub(super) struct Graphics {
    cell: [u16; 2],
    images: HashMap<u32, Arc<Image>>,
    order: VecDeque<u32>,
    numbers: HashMap<u32, u32>,
    animations: HashMap<u32, Animation>,
    showings: HashMap<u32, Vec<Showing>>,
    virtuals: Vec<Virtual>,
    relatives: Vec<Relative>,
    upload: Option<(Command, Option<Vec<u8>>)>,
    pending: Option<(Gather, Vec<u8>)>,
    decode: Option<Decode>,
    placed: Vec<Weak<Picture>>,
    serial: u64,
    assigned: u32,
    sealed: bool,
}
