#![cfg(unix)]

mod spool;

use std::borrow::Cow;
use std::ffi::OsStr;
use std::fmt;
use std::io::{ErrorKind, Write};
use std::os::fd::AsFd;

use dartel_gif as gif;
use dartel_image::{Animation, Image, MAX_SIDE, Repeat};
use dartel_jpeg as jpeg;
use dartel_png as png;
use dartel_webp as webp;
use hc_internal::base64;
use rustix::termios::tcgetwinsize;

pub use spool::{PATIENCE, SMALLEST, Spool, WORTHWHILE};

pub const LARGEST: u32 = 16384;
const CHUNK: usize = 4096;
const NUMBER: u32 = 1;
const QUOTA: usize = 256 << 20;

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
    Output(ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Format => {
                formatter.write_str("the file is not in an image format that icat reads")
            }
            Error::Large => formatter.write_str("the image is larger than 16384 pixels on a side"),
            Error::Damaged => formatter.write_str("the image data is damaged"),
            Error::Output(kind) => write!(formatter, "the image cannot be written: {kind}"),
        }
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

trait Wire {
    fn announce(&mut self, size: usize, count: usize) -> Result<(), Error>;

    fn text(&mut self, text: &[u8]);

    fn transmit(&mut self, keys: &str, payload: &[u8]) -> Result<(), Error>;
}

impl Wire for Vec<u8> {
    fn announce(&mut self, _: usize, _: usize) -> Result<(), Error> {
        Ok(())
    }

    fn text(&mut self, text: &[u8]) {
        self.extend_from_slice(text);
    }

    fn transmit(&mut self, keys: &str, payload: &[u8]) -> Result<(), Error> {
        let text = base64::encode(payload);
        let last = text.len().saturating_sub(1) / CHUNK;
        self.reserve(text.len() + keys.len() + (last + 1) * 12 + 16);
        for (index, chunk) in text.chunks(CHUNK).enumerate() {
            let more = u8::from(index < last);
            let _ = if index == 0 {
                write!(self, "\x1b_G{keys},m={more};")
            } else {
                write!(self, "\x1b_Gm={more};")
            };
            self.extend_from_slice(chunk);
            self.extend_from_slice(b"\x1b\\");
        }
        Ok(())
    }
}

fn escape(wire: &mut impl Wire, keys: &str, payload: &[u8], trails: bool) -> Result<(), Error> {
    wire.text(b"\r");
    wire.transmit(&format!("a=T,q=2,{keys}"), payload)?;
    if trails {
        wire.text(b"\n");
    }
    Ok(())
}

fn shrunk(image: &Image, [across, down]: [u32; 2]) -> Cow<'_, [u8]> {
    if [image.width, image.height] == [across, down] {
        Cow::Borrowed(&image.pixels)
    } else {
        Cow::Owned(image.scaled(across, down).pixels)
    }
}

fn animate(
    wire: &mut impl Wire,
    animation: &mut impl Animation,
    [across, down]: [u32; 2],
    quota: usize,
    trails: bool,
) -> Result<(), Error> {
    let first = animation.advance().ok_or(Error::Damaged)?;
    wire.text(b"\r");
    wire.transmit(
        &format!("a=T,q=2,f=32,s={across},v={down},I={NUMBER}"),
        &shrunk(first.image, [across, down]),
    )?;
    wire.text(format!("\x1b_Ga=a,q=2,I={NUMBER},r=1,z={}\x1b\\", first.delay).as_bytes());
    let size = across as usize * down as usize * 4;
    let mut held = size;
    while held + size <= quota
        && let Some(frame) = animation.advance()
    {
        wire.transmit(
            &format!(
                "a=f,q=2,f=32,s={across},v={down},I={NUMBER},X=1,z={}",
                frame.delay
            ),
            &shrunk(frame.image, [across, down]),
        )?;
        held += size;
    }
    let loops = match animation.repeat() {
        Repeat::Forever => 1,
        Repeat::Times(count) => u64::from(count) + 1,
    };
    wire.text(format!("\x1b_Ga=a,q=2,I={NUMBER},s=3,v={loops}\x1b\\").as_bytes());
    if trails {
        wire.text(b"\n");
    }
    Ok(())
}

fn compose(data: &[u8], window: Option<Window>, wire: &mut impl Wire) -> Result<(), Error> {
    let trails = |shown: u32| window.is_none_or(|window| shown.div_ceil(window.cell) < window.cols);
    if let Some([width, _]) = png::size(data).filter(|size| size[0].max(size[1]) <= MAX_SIDE) {
        wire.announce(data.len(), 1)?;
        return match window.filter(|window| width > window.width()) {
            Some(window) => escape(wire, &format!("f=100,c={}", window.cols), data, false),
            None => escape(wire, "f=100", data, trails(width)),
        };
    }
    let [width, height] = png::size(data)
        .or_else(|| gif::size(data))
        .or_else(|| jpeg::size(data))
        .or_else(|| webp::size(data))
        .ok_or(Error::Format)?;
    if width.max(height) > LARGEST {
        return Err(Error::Large);
    }
    let room = window.map_or(MAX_SIDE, |window| window.width().min(MAX_SIDE));
    let [across, down] = if width > room || height > MAX_SIDE {
        fit([width, height], room)
    } else {
        [width, height]
    };
    let size = across as usize * down as usize * 4;
    if let Some((count, mut frames)) = gif::frames(data, LARGEST)
        .map(|frames| (frames.count(), frames))
        .filter(|(count, _)| *count > 1)
    {
        wire.announce(size, count)?;
        return animate(wire, &mut frames, [across, down], QUOTA, trails(across));
    }
    if let Some((count, mut frames)) = webp::frames(data, LARGEST)
        .map(|frames| (frames.count(), frames))
        .filter(|(count, _)| *count > 1)
    {
        wire.announce(size, count)?;
        return animate(wire, &mut frames, [across, down], QUOTA, trails(across));
    }
    wire.announce(size, 1)?;
    let image = png::decode_within(data, LARGEST)
        .or_else(|| gif::decode(data, LARGEST))
        .or_else(|| jpeg::decode(data, LARGEST))
        .or_else(|| webp::decode(data, LARGEST))
        .ok_or(Error::Damaged)?;
    escape(
        wire,
        &format!("f=32,s={across},v={down}"),
        &shrunk(&image, [across, down]),
        trails(across),
    )
}

pub fn render(data: &[u8], window: Option<Window>) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    compose(data, window, &mut bytes)?;
    Ok(bytes)
}

#[must_use]
pub fn shares_files(
    session: Option<&OsStr>,
    executable: Option<&OsStr>,
    recording: Option<&OsStr>,
) -> bool {
    session.is_some() && executable.is_some() && recording.is_none()
}

#[cfg(test)]
mod tests {
    use dartel_image::{Animation, Frame, Image, Repeat};

    use super::animate;

    struct Film {
        image: Image,
        left: usize,
    }

    impl Animation for Film {
        fn advance(&mut self) -> Option<Frame<'_>> {
            self.left = self.left.checked_sub(1)?;
            Some(Frame {
                image: &self.image,
                delay: 40,
            })
        }

        fn repeat(&self) -> Repeat {
            Repeat::Forever
        }
    }

    fn sent(quota: usize) -> usize {
        let mut film = Film {
            image: Image {
                width: 1,
                height: 1,
                pixels: vec![0; 4],
            },
            left: 5,
        };
        let mut bytes = Vec::new();
        animate(&mut bytes, &mut film, [1, 1], quota, true).unwrap();
        String::from_utf8_lossy(&bytes).matches("a=f").count()
    }

    #[test]
    fn frames_within_the_quota_are_all_sent() {
        assert_eq!(sent(20), 4);
    }

    #[test]
    fn frames_past_the_quota_are_left_out() {
        assert_eq!(sent(12), 2);
    }
}
