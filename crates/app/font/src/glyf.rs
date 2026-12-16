use super::be;
use super::face::{Tables, Tag};
use super::fixed;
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
    scale: Option<i32>,
    phantom: i32,
    points: Vec<[i32; 2]>,
    curves: Vec<bool>,
    ends: Vec<usize>,
}

fn apply(scale: Option<i32>, value: i32) -> i32 {
    scale.map_or(value << 6, |scale| fixed::mul(value, scale))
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
        self.phantom = apply(self.scale, low - self.tables.bearing(self.data, glyph));
        if data.is_empty() {
            return Some(());
        }
        let contours = be::i16(data, 0)?;
        match usize::try_from(contours) {
            Ok(contours) => self.simple(data, contours),
            Err(_) => self.composite(data, depth),
        }
    }

    fn simple(&mut self, data: &[u8], contours: usize) -> Option<()> {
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
        for point in &mut self.points[base..] {
            *point = point.map(|value| apply(self.scale, value));
        }
        self.curves
            .extend(flags.iter().map(|&flag| flag & ON_CURVE != 0));
        Some(())
    }

    fn composite(&mut self, data: &[u8], depth: usize) -> Option<()> {
        let base = self.points.len();
        let mut at = 10;
        while let Some(flags) = be::u16(data, at) {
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
            let phantom = self.phantom;
            self.load(glyph, depth + 1)?;
            if flags & METRICS == 0 {
                self.phantom = phantom;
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
                if transformed && flags & (SCALED_OFFSET | UNSCALED_OFFSET) == SCALED_OFFSET {
                    x = fixed::mul(x, hypot(xx, xy));
                    y = fixed::mul(y, hypot(yy, yx));
                }
                [apply(self.scale, x), apply(self.scale, y)]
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
    let head = tables.table(data, Tag::Head)?;
    let mut loader = Loader {
        data,
        tables,
        glyf: tables.table(data, Tag::Glyf)?,
        loca: tables.table(data, Tag::Loca)?,
        long: be::i16(head, 50)? == 1,
        scale: fixed::scale(size, tables.units_per_em()),
        phantom: 0,
        points: Vec::new(),
        curves: Vec::new(),
        ends: Vec::new(),
    };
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
