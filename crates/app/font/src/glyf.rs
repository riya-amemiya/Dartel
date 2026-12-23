use std::ops::Range;

use super::be;
use super::face::{Tables, Tag};
use super::fixed;
use super::gvar::{Gvar, PHANTOMS};
use super::outline::Path;

const DEPTH: usize = 32;
const ON_CURVE: u8 = 1;
const X_SHORT: u8 = 2;
const Y_SHORT: u8 = 4;
const REPEAT: u8 = 8;
const X_SAME: u8 = 16;
const Y_SAME: u8 = 32;
const WORDS: u16 = 1;
const OFFSETS: u16 = 2;
const SCALE: u16 = 8;
const MORE: u16 = 0x20;
const AXES: u16 = 0x40;
const MATRIX: u16 = 0x80;
const METRICS: u16 = 0x200;
const SCALED_OFFSET: u16 = 0x800;
const UNSCALED_OFFSET: u16 = 0x1000;

struct Loader<'a> {
    data: &'a [u8],
    tables: &'a Tables,
    glyf: &'a [u8],
    loca: &'a [u8],
    long: bool,
    gvar: Option<Gvar<'a>>,
    scale: Option<i32>,
    phantom: i32,
    advance: i32,
    points: Vec<[i32; 2]>,
    curves: Vec<bool>,
    ends: Vec<usize>,
}

fn apply(scale: Option<i32>, value: i32) -> i32 {
    scale.map_or(value << 6, |scale| fixed::mul(value, scale))
}

fn finer(scale: Option<i32>, value: i32) -> i32 {
    scale.map_or(value, |scale| (fixed::mul(value, scale) + 32) >> 6)
}

fn shifted(value: i32, delta: i32) -> i32 {
    (value << 6).wrapping_add(delta.wrapping_add(0x200) >> 10)
}

fn moved(scale: Option<i32>, value: i32, delta: i32) -> i32 {
    finer(scale, shifted(value, delta))
}

fn hypot(a: i32, b: i32) -> i32 {
    let (a, b) = (a.wrapping_abs(), b.wrapping_abs());
    if a > b {
        a + ((3 * b) >> 3)
    } else {
        b + ((3 * a) >> 3)
    }
}

impl<'a> Loader<'a> {
    fn new(data: &'a [u8], tables: &'a Tables, scale: Option<i32>) -> Option<Loader<'a>> {
        let head = tables.table(data, Tag::Head)?;
        let coordinates = tables.coordinates();
        Some(Loader {
            data,
            tables,
            glyf: tables.table(data, Tag::Glyf)?,
            loca: tables.table(data, Tag::Loca)?,
            long: be::i16(head, 50)? == 1,
            gvar: tables
                .table(data, Tag::Gvar)
                .filter(|_| !coordinates.is_empty())
                .map(|gvar| Gvar::new(gvar, coordinates)),
            scale,
            phantom: 0,
            advance: 0,
            points: Vec::new(),
            curves: Vec::new(),
            ends: Vec::new(),
        })
    }

    fn glyph(&self, glyph: u16) -> Option<&'a [u8]> {
        let index = usize::from(glyph);
        let (start, end) = if self.long {
            (
                be::u32(self.loca, index * 4)? as usize,
                be::u32(self.loca, index * 4 + 4)? as usize,
            )
        } else {
            (
                usize::from(be::u16(self.loca, index * 2)?) * 2,
                usize::from(be::u16(self.loca, index * 2 + 2)?) * 2,
            )
        };
        if start == end {
            return Some(&[]);
        }
        self.glyf.get(start..end)
    }

    fn load(&mut self, glyph: u16, depth: usize) -> Option<()> {
        if depth > DEPTH {
            return None;
        }
        let data = self.glyph(glyph)?;
        let low = if data.is_empty() {
            0
        } else {
            i32::from(be::i16(data, 2)?)
        };
        let left = low - self.tables.bearing(self.data, glyph);
        self.phantom = apply(self.scale, left);
        self.advance = i32::from(self.tables.width(self.data, glyph)) << 6;
        if data.is_empty() {
            let base = self.points.len();
            self.deltas(glyph, left, base..base, 0);
            return Some(());
        }
        let contours = be::i16(data, 0)?;
        match usize::try_from(contours) {
            Ok(contours) => self.simple(data, contours, glyph, left),
            Err(_) => self.composite(data, depth, glyph, left),
        }
    }

    fn deltas(
        &mut self,
        glyph: u16,
        left: i32,
        points: Range<usize>,
        parts: usize,
    ) -> Option<Vec<[i32; 2]>> {
        let ends: Vec<usize> = self
            .ends
            .iter()
            .filter_map(|end| end.checked_sub(points.start))
            .collect();
        let count = points.len() + parts;
        let deltas =
            self.gvar
                .as_ref()?
                .deltas(glyph, &self.points[points], &ends, count + PHANTOMS)?;
        let [near, far] = [deltas[count][0], deltas[count + 1][0]];
        self.phantom = moved(self.scale, left, near);
        self.advance = shifted(self.advance >> 6, far.wrapping_sub(near));
        Some(deltas)
    }

    fn simple(&mut self, data: &[u8], contours: usize, glyph: u16, left: i32) -> Option<()> {
        let base = self.points.len();
        let ends = data.get(10..10 + contours * 2)?;
        let mut last = 0;
        for pair in ends.as_chunks::<2>().0 {
            let end = u16::from_be_bytes(*pair);
            if end < last {
                return None;
            }
            last = end;
            self.ends.push(base + usize::from(end));
        }
        let count = ends
            .as_chunks::<2>()
            .0
            .last()
            .map_or(0, |&pair| usize::from(u16::from_be_bytes(pair)) + 1);
        let instructions = usize::from(be::u16(data, 10 + contours * 2)?);
        let mut at = 12 + contours * 2 + instructions;
        let mut flags = vec![0u8; count];
        let mut filled = 0;
        while filled < count {
            let Some(&flag) = data.get(at) else {
                break;
            };
            at += 1;
            if flag & REPEAT == 0 {
                flags[filled] = flag;
                filled += 1;
            } else {
                let repeat = (usize::from(*data.get(at)?) + 1).min(count - filled);
                at += 1;
                flags[filled..filled + repeat].fill(flag);
                filled += repeat;
            }
        }
        self.points.resize(base + count, [0; 2]);
        let mut x = 0i32;
        for (flag, point) in flags.iter().zip(&mut self.points[base..]) {
            let delta = if flag & X_SHORT != 0 {
                let delta = i32::from(*data.get(at)?);
                at += 1;
                if flag & X_SAME == 0 { -delta } else { delta }
            } else if flag & X_SAME == 0 {
                let delta = i32::from(be::i16(data, at)?);
                at += 2;
                delta
            } else {
                0
            };
            x = x.wrapping_add(delta);
            point[0] = x;
        }
        let mut y = 0i32;
        for (flag, point) in flags.iter().zip(&mut self.points[base..]) {
            let delta = if flag & Y_SHORT != 0 {
                let delta = i32::from(*data.get(at)?);
                at += 1;
                if flag & Y_SAME == 0 { -delta } else { delta }
            } else if flag & Y_SAME == 0 {
                let delta = i32::from(be::i16(data, at)?);
                at += 2;
                delta
            } else {
                0
            };
            y = y.wrapping_add(delta);
            point[1] = y;
        }
        if let Some(deltas) = self.deltas(glyph, left, base..base + count, 0) {
            for (point, delta) in self.points[base..].iter_mut().zip(deltas) {
                *point = [0, 1].map(|axis| moved(self.scale, point[axis], delta[axis]));
            }
        } else {
            for point in &mut self.points[base..] {
                *point = point.map(|value| apply(self.scale, value));
            }
        }
        self.curves
            .extend(flags.iter().map(|&flag| flag & ON_CURVE != 0));
        Some(())
    }

    fn composite(&mut self, data: &[u8], depth: usize, glyph: u16, left: i32) -> Option<()> {
        let base = self.points.len();
        let deltas = self
            .deltas(glyph, left, base..base, parts(data))
            .unwrap_or_default();
        let mut deltas = deltas.into_iter();
        let mut at = 10;
        while let Some(flags) = be::u16(data, at) {
            let delta = deltas.next();
            let Some(glyph) = be::u16(data, at + 2) else {
                break;
            };
            at += 4;
            let words = flags & WORDS != 0;
            let offsets = flags & OFFSETS != 0;
            let arguments = if words {
                let pair = (be::u16(data, at), be::u16(data, at + 2));
                at += 4;
                pair.0.zip(pair.1)
            } else {
                let pair = (be::u8(data, at), be::u8(data, at + 1));
                at += 2;
                pair.0.zip(pair.1).map(|(first, second)| {
                    if offsets {
                        (
                            i16::from(first.cast_signed()).cast_unsigned(),
                            i16::from(second.cast_signed()).cast_unsigned(),
                        )
                    } else {
                        (u16::from(first), u16::from(second))
                    }
                })
            };
            let Some((first, second)) = arguments else {
                break;
            };
            let mut matrix = [fixed::ONE >> 2, 0, 0, fixed::ONE >> 2];
            let read = |at: usize| be::i16(data, at).map(i32::from);
            let parts = if flags & SCALE != 0 {
                read(at).map(|scale| {
                    at += 2;
                    [scale, 0, 0, scale]
                })
            } else if flags & AXES != 0 {
                read(at).zip(read(at + 2)).map(|(xx, yy)| {
                    at += 4;
                    [xx, 0, 0, yy]
                })
            } else if flags & MATRIX != 0 {
                read(at)
                    .zip(read(at + 2))
                    .zip(read(at + 4).zip(read(at + 6)))
                    .map(|((xx, yx), (xy, yy))| {
                        at += 8;
                        [xx, yx, xy, yy]
                    })
            } else {
                Some(matrix)
            };
            let Some(parts) = parts else {
                break;
            };
            matrix = parts;
            let start = self.points.len();
            let (phantom, advance) = (self.phantom, self.advance);
            self.load(glyph, depth + 1)?;
            if flags & METRICS == 0 {
                self.phantom = phantom;
                self.advance = advance;
            }
            let end = self.points.len();
            let [xx, yx, xy, yy] = matrix.map(|part| part * 4);
            let transformed = flags & (SCALE | AXES | MATRIX) != 0;
            if transformed {
                for point in &mut self.points[start..end] {
                    let [x, y] = *point;
                    *point = [
                        fixed::mul(x, xx).wrapping_add(fixed::mul(y, xy)),
                        fixed::mul(x, yx).wrapping_add(fixed::mul(y, yy)),
                    ];
                }
            }
            let offset = if offsets {
                let (mut x, mut y) = (
                    i32::from(first.cast_signed()),
                    i32::from(second.cast_signed()),
                );
                if let Some(delta) = delta {
                    [x, y] = [shifted(x, delta[0]), shifted(y, delta[1])];
                }
                if transformed && flags & (SCALED_OFFSET | UNSCALED_OFFSET) == SCALED_OFFSET {
                    x = fixed::mul(x, hypot(xx, xy));
                    y = fixed::mul(y, hypot(yy, yx));
                }
                [x, y].map(|value| {
                    if delta.is_some() {
                        finer(self.scale, value)
                    } else {
                        apply(self.scale, value)
                    }
                })
            } else {
                let anchor = self.points.get(base + usize::from(first))?;
                let point = self.points.get(start + usize::from(second))?;
                [
                    anchor[0].wrapping_sub(point[0]),
                    anchor[1].wrapping_sub(point[1]),
                ]
            };
            if offset != [0, 0] {
                for point in &mut self.points[start..end] {
                    *point = [
                        point[0].wrapping_add(offset[0]),
                        point[1].wrapping_add(offset[1]),
                    ];
                }
            }
            if flags & MORE == 0 {
                break;
            }
        }
        Some(())
    }
}

fn parts(data: &[u8]) -> usize {
    let mut at = 10;
    let mut count = 0;
    while let Some(flags) = be::u16(data, at) {
        count += 1;
        at += if flags & WORDS == 0 { 6 } else { 8 };
        at += if flags & SCALE != 0 {
            2
        } else if flags & AXES != 0 {
            4
        } else if flags & MATRIX != 0 {
            8
        } else {
            0
        };
        if flags & MORE == 0 {
            break;
        }
    }
    count
}

fn midpoint(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    [a[0].wrapping_add(b[0]) / 2, a[1].wrapping_add(b[1]) / 2]
}

fn float(point: [i32; 2]) -> [f32; 2] {
    point.map(|value| value as f32 * (1.0 / 64.0))
}

fn contour(points: &[[i32; 2]], curves: &[bool], path: &mut Path) {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return;
    };
    let mut skip_first = true;
    let mut omit_last = false;
    let start = if curves[0] {
        first
    } else if curves[points.len() - 1] {
        skip_first = false;
        omit_last = true;
        last
    } else {
        skip_first = false;
        midpoint(last, first)
    };
    path.move_to(float(start));
    let mut pending = None;
    let from = usize::from(skip_first);
    let to = points.len() - usize::from(omit_last);
    for (&point, &curve) in points[from..to].iter().zip(&curves[from..to]) {
        pending = emit(pending, point, curve, path);
    }
    if pending.is_some() {
        emit(pending, start, true, path);
    }
    path.close();
}

fn emit(
    pending: Option<[i32; 2]>,
    point: [i32; 2],
    curve: bool,
    path: &mut Path,
) -> Option<[i32; 2]> {
    match (pending, curve) {
        (None, true) => {
            path.line_to(float(point));
            None
        }
        (None, false) => Some(point),
        (Some(control), false) => {
            path.quad_to(float(control), float(midpoint(control, point)));
            Some(point)
        }
        (Some(control), true) => {
            path.quad_to(float(control), float(point));
            None
        }
    }
}

pub(crate) fn outline(
    data: &[u8],
    tables: &Tables,
    glyph: u16,
    size: f32,
    path: &mut Path,
) -> Option<()> {
    let mut loader = Loader::new(data, tables, fixed::scale(size, tables.units_per_em()))?;
    loader.load(glyph, 0)?;
    if loader.phantom != 0 {
        for point in &mut loader.points {
            point[0] = point[0].wrapping_sub(loader.phantom);
        }
    }
    let mut start = 0;
    for &end in &loader.ends {
        if end < start || end >= loader.points.len() {
            return None;
        }
        contour(
            &loader.points[start..=end],
            &loader.curves[start..=end],
            path,
        );
        start = end + 1;
    }
    Some(())
}

pub(crate) fn advance(data: &[u8], tables: &Tables, glyph: u16) -> Option<f32> {
    let mut loader = Loader::new(data, tables, None)?;
    loader.load(glyph, 0)?;
    Some(loader.advance as f32 * (1.0 / 64.0))
}

#[cfg(test)]
mod tests {
    use super::{advance, outline};
    use crate::face::Tables;
    use crate::outline::Path;

    const SQUARE: u16 = 0;
    const PAIR: u16 = 1;

    fn words(values: &[u16]) -> Vec<u8> {
        values.iter().copied().flat_map(u16::to_be_bytes).collect()
    }

    fn font(glyphs: &[&[u8]], deltas: &[&[u8]]) -> Vec<u8> {
        let count = glyphs.len() as u16;
        let offsets = |parts: &[&[u8]]| {
            let ends = parts.iter().scan(0, |end, part| {
                *end += part.len() as u16 / 2;
                Some(*end)
            });
            words(&[0].into_iter().chain(ends).collect::<Vec<_>>())
        };
        let mut head = vec![0; 54];
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = vec![0; 36];
        hhea[34..].copy_from_slice(&count.to_be_bytes());
        let mut fvar = words(&[1, 0, 16, 2, 1, 20, 0, 4]);
        fvar.extend(b"wght");
        fvar.extend(words(&[400, 0, 400, 0, 700, 0, 0, 0]));
        let shared = 22 + count * 2;
        let mut gvar = words(&[1, 0, 1, 1, 0, shared, count, 0, 0, shared + 2]);
        gvar.extend(offsets(deltas));
        gvar.extend([0x40, 0]);
        gvar.extend(deltas.concat());
        let tables = [
            (b"fvar", fvar),
            (b"glyf", glyphs.concat()),
            (b"gvar", gvar),
            (b"head", head),
            (b"hhea", hhea),
            (b"hmtx", words(&[600, 0]).repeat(glyphs.len())),
            (b"loca", offsets(glyphs)),
        ];
        let mut font = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut start = 12 + tables.len() * 16;
        for (tag, table) in &tables {
            font.extend(*tag);
            for value in [0, start, table.len()] {
                font.extend((value as u32).to_be_bytes());
            }
            start += table.len();
        }
        font.extend(tables.map(|(_, table)| table).concat());
        font
    }

    fn sample() -> Vec<u8> {
        let mut square = words(&[1, 0, 0, 100, 100, 3, 0]);
        square.extend([0x31, 0x33, 0x35, 0x23, 100, 100, 100, 0]);
        let mut pair = words(&[0xFFFF, 0, 0, 100, 100]);
        pair.extend(words(&[0x22, SQUARE, 0]));
        pair.extend(words(&[0x02, SQUARE, 100 << 8]));
        let thicker = [0x80, 1, 0, 8, 0, 5, 0, 0, 3, 2, 0, 1, 4, 2, 0, 20, 40, 0x82];
        let wider = [0x80, 1, 0, 8, 0, 3, 0, 0, 1, 0, 1, 0, 60, 0x80];
        font(&[&square, &pair], &[&thicker, &wider])
    }

    fn points(weight: u16, glyph: u16) -> Vec<[f32; 2]> {
        let data = sample();
        let tables = Tables::read(&data, 0).unwrap().vary(&data, weight);
        let mut path = Path::default();
        outline(&data, &tables, glyph, 1000.0, &mut path).unwrap();
        path.points
    }

    fn width(weight: u16, glyph: u16) -> Option<f32> {
        let data = sample();
        let tables = Tables::read(&data, 0)?.vary(&data, weight);
        advance(&data, &tables, glyph)
    }

    #[test]
    fn deltas_move_the_points_of_a_glyph() {
        let square = |right: f32| [[0.0, 0.0], [right, 0.0], [right, 100.0], [0.0, 100.0]];
        assert_eq!(points(400, SQUARE)[..4], square(100.0));
        assert_eq!(points(550, SQUARE)[..4], square(110.0));
        assert_eq!(points(700, SQUARE)[..4], square(120.0));
    }

    #[test]
    fn deltas_move_the_parts_of_a_composite() {
        let lefts = |weight| {
            let points = points(weight, PAIR);
            [points[0], points[points.len() / 2]]
        };
        assert_eq!(lefts(400), [[0.0, 0.0], [100.0, 0.0]]);
        assert_eq!(lefts(700), [[0.0, 0.0], [160.0, 0.0]]);
    }

    #[test]
    fn deltas_of_the_phantom_points_change_the_advance() {
        assert_eq!(width(400, SQUARE), Some(600.0));
        assert_eq!(width(550, SQUARE), Some(620.0));
        assert_eq!(width(700, SQUARE), Some(640.0));
        assert_eq!(width(700, PAIR), Some(600.0));
    }
}
