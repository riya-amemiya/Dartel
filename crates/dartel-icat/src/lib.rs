#![cfg(unix)]

use std::fmt;
use std::io::Write;
use std::os::fd::AsFd;

use dartel_image::{MAX_SIDE, base64, png};
use rustix::termios::tcgetwinsize;

pub const LARGEST: u32 = 16384;
const CHUNK: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    cols: u32,
    cell: u32,
}

impl Window {
    #[must_use]
    pub fn new(cols: u16, width: u16) -> Option<Window> {
        (cols != 0 && width >= cols).then(|| Window {
            cols: u32::from(cols),
            cell: u32::from(width / cols),
        })
    }

    #[must_use]
    pub fn of(terminal: impl AsFd) -> Option<Window> {
        tcgetwinsize(terminal)
            .ok()
            .and_then(|size| Window::new(size.ws_col, size.ws_xpixel))
    }

    fn width(self) -> u32 {
        self.cols * self.cell
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Format,
    Large,
    Damaged,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Error::Format => "the file is not a PNG image",
            Error::Large => "the image is larger than 16384 pixels on a side",
            Error::Damaged => "the image data is damaged",
        })
    }
}

impl std::error::Error for Error {}

fn fit([width, height]: [u32; 2], room: u32) -> [u32; 2] {
    let scale = |length: u32, to: u32, from: u32| {
        ((u64::from(length) * u64::from(to) / u64::from(from)) as u32).max(1)
    };
    if u64::from(width) * u64::from(MAX_SIDE) >= u64::from(height) * u64::from(room) {
        [room, scale(height, room, width)]
    } else {
        [scale(width, MAX_SIDE, height), MAX_SIDE]
    }
}

fn escape(keys: &str, payload: &[u8], trails: bool) -> Vec<u8> {
    let text = base64::encode(payload);
    let last = text.len().saturating_sub(1) / CHUNK;
    let mut bytes = Vec::with_capacity(text.len() + keys.len() + (last + 1) * 12 + 16);
    bytes.push(b'\r');
    for (index, chunk) in text.chunks(CHUNK).enumerate() {
        let more = u8::from(index < last);
        let _ = if index == 0 {
            write!(bytes, "\x1b_Ga=T,q=2,{keys},m={more};")
        } else {
            write!(bytes, "\x1b_Gm={more};")
        };
        bytes.extend_from_slice(chunk);
        bytes.extend_from_slice(b"\x1b\\");
    }
    if trails {
        bytes.push(b'\n');
    }
    bytes
}

pub fn render(data: &[u8], window: Option<Window>) -> Result<Vec<u8>, Error> {
    let [width, height] = png::size(data).ok_or(Error::Format)?;
    let trails = |shown: u32| window.is_none_or(|window| shown.div_ceil(window.cell) < window.cols);
    if width.max(height) <= MAX_SIDE {
        return Ok(match window.filter(|window| width > window.width()) {
            Some(window) => escape(&format!("f=100,c={}", window.cols), data, false),
            None => escape("f=100", data, trails(width)),
        });
    }
    if width.max(height) > LARGEST {
        return Err(Error::Large);
    }
    let image = png::decode_within(data, LARGEST).ok_or(Error::Damaged)?;
    let [across, down] = fit(
        [width, height],
        window.map_or(MAX_SIDE, |window| window.width().min(MAX_SIDE)),
    );
    Ok(escape(
        &format!("f=32,s={across},v={down}"),
        &image.scaled(across, down).pixels,
        trails(across),
    ))
}
