use super::frame::Frame;
use super::upsample::Line;

pub(super) struct Output {
    pub(super) lines: Vec<Line>,
    pub(super) pixels: Vec<u8>,
}

impl Output {
    pub(super) fn emit(&mut self, frame: &Frame, bands: &[Vec<u8>], band: usize, space: Space) {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Space {
    Gray,
    Ycc,
    Rgb,
    Cmyk,
    Ycck,
}

impl Space {
    pub(super) fn new(count: usize, adobe: Option<u8>, jfif: bool) -> Space {
        match (count, adobe) {
            (1, _) => Space::Gray,
            (3, Some(0)) if !jfif => Space::Rgb,
            (3, _) => Space::Ycc,
            (_, Some(0) | None) => Space::Cmyk,
            _ => Space::Ycck,
        }
    }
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
