use dartel_term::{Attrs, Color, Palette, Rgb, Style, Tile};

use super::{Glyph, Look};
use crate::gpu::Quad;

pub(super) fn blend(ink: Rgb, paper: Rgb) -> Rgb {
    let mix = |ink: u8, paper: u8| ((u16::from(ink) * 2 + u16::from(paper)) / 3) as u8;
    Rgb::new(
        mix(ink.r, paper.r),
        mix(ink.g, paper.g),
        mix(ink.b, paper.b),
    )
}

pub(super) fn tint(paper: Rgb, ink: Rgb) -> Rgb {
    let mix = |paper: u8, ink: u8| ((u16::from(paper) * 7 + u16::from(ink)) / 8) as u8;
    Rgb::new(
        mix(paper.r, ink.r),
        mix(paper.g, ink.g),
        mix(paper.b, ink.b),
    )
}

pub(super) fn look(style: Style, palette: &Palette, reverse: bool) -> Look {
    let inverse = style.attrs.contains(Attrs::INVERSE) != reverse;
    let foreground = palette.resolve(style.foreground, palette.foreground);
    let background = palette.resolve(style.background, palette.background);
    let (ink, paper) = if inverse {
        (background, foreground)
    } else {
        (foreground, background)
    };
    let ink = if style.attrs.contains(Attrs::HIDDEN) {
        paper
    } else if style.attrs.contains(Attrs::DIM) {
        blend(ink, paper)
    } else {
        ink
    };
    let mut attrs = style.attrs;
    if style.link != 0 && !attrs.contains(Attrs::ANY_UNDERLINE) {
        attrs.set(Attrs::UNDERLINE, true);
    }
    Look {
        foreground: ink,
        background: (inverse || style.background != Color::DEFAULT).then_some(paper),
        underline: palette.resolve(style.underline, ink),
        attrs,
        face: face(style.attrs),
    }
}

pub(super) fn face(attrs: Attrs) -> usize {
    usize::from(attrs.contains(Attrs::BOLD)) + 2 * usize::from(attrs.contains(Attrs::ITALIC))
}

pub(super) fn solid(x: i32, y: i32, width: i32, height: i32, color: Rgb, alpha: u8) -> Quad {
    Quad {
        rect: [x as i16, y as i16, width as i16, height as i16],
        source: [0; 4],
        color: [color.r, color.g, color.b, alpha],
    }
}

pub(super) fn textured(x: i32, y: i32, glyph: Glyph, color: Rgb) -> Quad {
    Quad {
        rect: [
            x as i16,
            y as i16,
            glyph.size[0] as i16,
            glyph.size[1] as i16,
        ],
        source: [
            glyph.origin[0],
            glyph.origin[1],
            glyph.size[0],
            glyph.size[1],
        ],
        color: if glyph.colored {
            [u8::MAX; 4]
        } else {
            [color.r, color.g, color.b, u8::MAX]
        },
    }
}

pub(super) fn pictured(tile: &Tile, origin: [i32; 2], cell: [i32; 2]) -> Quad {
    let edge = |offset: u32, axis: usize| {
        origin[axis]
            + (i64::from(offset) * i64::from(cell[axis]) / i64::from(tile.cell[axis])) as i32
    };
    let (left, top) = (edge(u32::from(tile.left), 0), edge(u32::from(tile.top), 1));
    Quad {
        rect: [
            left as i16,
            top as i16,
            (edge(u32::from(tile.left) + tile.width, 0) - left) as i16,
            (edge(u32::from(tile.top) + tile.height, 1) - top) as i16,
        ],
        source: [
            tile.x as u16,
            tile.y as u16,
            tile.width as u16,
            tile.height as u16,
        ],
        color: [u8::MAX; 4],
    }
}

pub(super) fn centering(span: i32, glyph: Glyph) -> i32 {
    if (span - i32::from(glyph.advance)).abs() <= 1 {
        0
    } else {
        (span - i32::from(glyph.advance)) / 2
    }
}
