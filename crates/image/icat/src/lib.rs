#![cfg(unix)]

use std::borrow::Cow;
use std::fmt;
use std::io::Write;
use std::os::fd::AsFd;

use dartel_base64 as base64;
use dartel_gif as gif;
use dartel_image::{Animation, Image, MAX_SIDE, Repeat};
use dartel_jpeg as jpeg;
use dartel_png as png;
use dartel_webp as webp;
use rustix::termios::tcgetwinsize;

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
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Error::Format => "the file is not in an image format that icat reads",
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

fn transmit(bytes: &mut Vec<u8>, keys: &str, payload: &[u8]) {
    let text = base64::encode(payload);
    let last = text.len().saturating_sub(1) / CHUNK;
    bytes.reserve(text.len() + keys.len() + (last + 1) * 12 + 16);
    for (index, chunk) in text.chunks(CHUNK).enumerate() {
        let more = u8::from(index < last);
        let _ = if index == 0 {
            write!(bytes, "\x1b_G{keys},m={more};")
        } else {
            write!(bytes, "\x1b_Gm={more};")
        };
        bytes.extend_from_slice(chunk);
        bytes.extend_from_slice(b"\x1b\\");
    }
}

fn escape(keys: &str, payload: &[u8], trails: bool) -> Vec<u8> {
    let mut bytes = vec![b'\r'];
    transmit(&mut bytes, &format!("a=T,q=2,{keys}"), payload);
    if trails {
        bytes.push(b'\n');
    }
    bytes
}

fn shrunk(image: &Image, [across, down]: [u32; 2]) -> Cow<'_, [u8]> {
    if [image.width, image.height] == [across, down] {
        Cow::Borrowed(&image.pixels)
    } else {
        Cow::Owned(image.scaled(across, down).pixels)
    }
}

fn animate(
    animation: &mut impl Animation,
    [across, down]: [u32; 2],
    quota: usize,
    trails: bool,
) -> Option<Vec<u8>> {
    let mut bytes = vec![b'\r'];
    let first = animation.advance()?;
    transmit(
        &mut bytes,
        &format!("a=T,q=2,f=32,s={across},v={down},I={NUMBER}"),
        &shrunk(first.image, [across, down]),
    );
    let _ = write!(
        bytes,
        "\x1b_Ga=a,q=2,I={NUMBER},r=1,z={}\x1b\\",
        first.delay
    );
    let size = across as usize * down as usize * 4;
    let mut held = size;
    while held + size <= quota
        && let Some(frame) = animation.advance()
    {
        transmit(
            &mut bytes,
            &format!(
                "a=f,q=2,f=32,s={across},v={down},I={NUMBER},X=1,z={}",
                frame.delay
            ),
            &shrunk(frame.image, [across, down]),
        );
        held += size;
    }
    let loops = match animation.repeat() {
        Repeat::Forever => 1,
        Repeat::Times(count) => u64::from(count) + 1,
    };
    let _ = write!(bytes, "\x1b_Ga=a,q=2,I={NUMBER},s=3,v={loops}\x1b\\");
    if trails {
        bytes.push(b'\n');
    }
    Some(bytes)
}

pub fn render(data: &[u8], window: Option<Window>) -> Result<Vec<u8>, Error> {
    let trails = |shown: u32| window.is_none_or(|window| shown.div_ceil(window.cell) < window.cols);
    if let Some([width, _]) = png::size(data).filter(|size| size[0].max(size[1]) <= MAX_SIDE) {
        return Ok(match window.filter(|window| width > window.width()) {
            Some(window) => escape(&format!("f=100,c={}", window.cols), data, false),
            None => escape("f=100", data, trails(width)),
        });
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
    if let Some(mut frames) = gif::frames(data, LARGEST).filter(|frames| frames.count() > 1) {
        return animate(&mut frames, [across, down], QUOTA, trails(across)).ok_or(Error::Damaged);
    }
    if let Some(mut frames) = webp::frames(data, LARGEST).filter(|frames| frames.count() > 1) {
        return animate(&mut frames, [across, down], QUOTA, trails(across)).ok_or(Error::Damaged);
    }
    let image = png::decode_within(data, LARGEST)
        .or_else(|| gif::decode(data, LARGEST))
        .or_else(|| jpeg::decode(data, LARGEST))
        .or_else(|| webp::decode(data, LARGEST))
        .ok_or(Error::Damaged)?;
    Ok(escape(
        &format!("f=32,s={across},v={down}"),
        &shrunk(&image, [across, down]),
        trails(across),
    ))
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
        String::from_utf8_lossy(&animate(&mut film, [1, 1], quota, true).unwrap())
            .matches("a=f")
            .count()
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
