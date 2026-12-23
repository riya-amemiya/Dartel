use super::be;
use super::face::{Tables, Tag};
use super::fixed;
use super::outline::Path;
use super::variation::Store;

const LIMIT: usize = 513;
const NESTING: u32 = 10;
const OVERFLOW: i32 = 0x7FFF_FFFF;
const NUMBER_LIMIT: i32 = 0xCCC_CCCC;
const INTEGER_LIMIT: i32 = 0x7FFF;
const TENS: [i32; 10] = [
    1,
    10,
    100,
    1000,
    10000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];
const IDENTITY: [i32; 6] = [fixed::ONE, 0, 0, fixed::ONE, 0, 0];

#[rustfmt::skip]
const STANDARD: [u8; 256] = [
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      1,   2,   3,   4,   5,   6,   7,   8,   9,  10,  11,  12,  13,  14,  15,  16,
     17,  18,  19,  20,  21,  22,  23,  24,  25,  26,  27,  28,  29,  30,  31,  32,
     33,  34,  35,  36,  37,  38,  39,  40,  41,  42,  43,  44,  45,  46,  47,  48,
     49,  50,  51,  52,  53,  54,  55,  56,  57,  58,  59,  60,  61,  62,  63,  64,
     65,  66,  67,  68,  69,  70,  71,  72,  73,  74,  75,  76,  77,  78,  79,  80,
     81,  82,  83,  84,  85,  86,  87,  88,  89,  90,  91,  92,  93,  94,  95,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0,  96,  97,  98,  99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110,
      0, 111, 112, 113, 114,   0, 115, 116, 117, 118, 119, 120, 121, 122,   0, 123,
      0, 124, 125, 126, 127, 128, 129, 130, 131,   0, 132, 133,   0, 134, 135, 136,
    137,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,   0,
      0, 138,   0, 139,   0,   0,   0,   0, 140, 141, 142, 143,   0,   0,   0,   0,
      0, 144,   0,   0,   0, 145,   0,   0, 146, 147, 148, 149,   0,   0,   0,   0,
];

#[derive(Clone, Copy, Default)]
struct Index<'a> {
    data: &'a [u8],
    count: usize,
    size: usize,
    offsets: usize,
}

impl<'a> Index<'a> {
    fn read(data: &'a [u8], wide: bool) -> Option<(Index<'a>, usize)> {
        let (count, header) = if wide {
            (be::u32(data, 0)? as usize, 4)
        } else {
            (usize::from(be::u16(data, 0)?), 2)
        };
        if count == 0 {
            return Some((Index::default(), header));
        }
        let size = usize::from(be::u8(data, header)?);
        let index = Index {
            data,
            count,
            size,
            offsets: header + 1,
        };
        let end = index.offset(count)?;
        Some((index, header + 1 + (count + 1) * size + end))
    }

    fn offset(&self, index: usize) -> Option<usize> {
        let at = self.offsets + index * self.size;
        let value = match self.size {
            1 => u32::from(be::u8(self.data, at)?),
            2 => u32::from(be::u16(self.data, at)?),
            3 => be::u24(self.data, at)?,
            4 => be::u32(self.data, at)?,
            _ => return None,
        };
        (value as usize).checked_sub(1)
    }

    fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index >= self.count {
            return None;
        }
        let base = self.offsets + (self.count + 1) * self.size;
        let start = base.checked_add(self.offset(index)?)?;
        let end = base.checked_add(self.offset(index + 1)?)?;
        self.data.get(start..end)
    }

    fn bias(&self) -> i32 {
        if self.count < 1240 {
            107
        } else if self.count < 33900 {
            1131
        } else {
            32768
        }
    }
}

struct Stack {
    values: [i32; LIMIT],
    real: [bool; LIMIT],
    top: usize,
}

impl Stack {
    fn new() -> Stack {
        Stack {
            values: [0; LIMIT],
            real: [false; LIMIT],
            top: 0,
        }
    }

    fn push(&mut self, value: i32, real: bool) -> Option<()> {
        if self.top >= LIMIT {
            return None;
        }
        self.values[self.top] = value;
        self.real[self.top] = real;
        self.top += 1;
        Some(())
    }

    fn pop(&mut self) -> Option<usize> {
        self.top = self.top.checked_sub(1)?;
        Some(self.top)
    }

    fn fixed(&self, index: usize) -> i32 {
        match self.values.get(index) {
            Some(&value) if self.real[index] => value,
            Some(&value) => value << 16,
            None => 0,
        }
    }

    fn int(&self, index: usize) -> Option<i32> {
        match self.values.get(index) {
            Some(_) if self.real[index] => None,
            Some(&value) => Some(value),
            None => Some(0),
        }
    }

    fn pop_fixed(&mut self) -> Option<i32> {
        let index = self.pop()?;
        Some(self.fixed(index))
    }

    fn pop_int(&mut self) -> Option<i32> {
        let index = self.pop()?;
        self.int(index)
    }

    fn array<const N: usize>(&self, first: usize) -> [i32; N] {
        let mut result = [0; N];
        for (offset, slot) in result.iter_mut().enumerate() {
            let index = first + offset;
            if index < self.top {
                *slot = self.fixed(index);
            }
        }
        result
    }

    fn blend(&mut self, scalars: &[i32]) -> Option<()> {
        let count = usize::try_from(self.pop_int()?).ok()?;
        if count > self.top {
            return None;
        }
        let operands = count.checked_mul(scalars.len() + 1)?;
        let start = self.top.checked_sub(operands)?;
        for index in start..self.top {
            if !self.real[index] {
                self.values[index] <<= 16;
                self.real[index] = true;
            }
        }
        self.top = start + count;
        if !scalars.is_empty() {
            let (values, deltas) = self.values[start..start + operands].split_at_mut(count);
            for (value, deltas) in values.iter_mut().zip(deltas.chunks_exact(scalars.len())) {
                *value = deltas
                    .iter()
                    .zip(scalars)
                    .fold(*value, |sum, (&delta, &scalar)| {
                        sum.wrapping_add(fixed::mul(delta, scalar))
                    });
            }
        }
        Some(())
    }
}

#[derive(Clone, Copy)]
struct Real {
    number: i32,
    sign: i32,
    exponent: i32,
    shift: i32,
    integer: i32,
    fraction: i32,
    error: Option<i32>,
}

fn real(data: &[u8], at: &mut usize) -> Option<Real> {
    let mut phase = 0;
    let mut real = Real {
        number: 0,
        sign: 1,
        exponent: 0,
        shift: 0,
        integer: 0,
        fraction: 0,
        error: None,
    };
    let mut exponent_sign = 1;
    'outer: loop {
        let byte = *data.get(*at)?;
        *at += 1;
        for nibble in [byte >> 4, byte & 15] {
            match (phase, nibble) {
                (0, 0..=9) => {
                    if real.number >= NUMBER_LIMIT {
                        real.shift += 1;
                    } else if nibble != 0 || real.number != 0 {
                        real.number = real.number * 10 + i32::from(nibble);
                        real.integer += 1;
                    }
                }
                (0, 0xE) => real.sign = -1,
                (0, 0xA) => phase = 1,
                (0 | 1, 0xB) => phase = 2,
                (0 | 1, 0xC) => {
                    phase = 2;
                    exponent_sign = -1;
                }
                (1, 0..=9) => {
                    if nibble == 0 && real.number == 0 {
                        real.shift -= 1;
                    } else if real.number < NUMBER_LIMIT && real.fraction < 9 {
                        real.number = real.number * 10 + i32::from(nibble);
                        real.fraction += 1;
                    }
                }
                (2, 0..=9) => {
                    if real.exponent > 1000 {
                        real.error = Some(if exponent_sign == -1 { 0 } else { OVERFLOW });
                        return Some(real);
                    }
                    real.exponent = real.exponent * 10 + i32::from(nibble);
                }
                _ => break 'outer,
            }
        }
    }
    real.exponent *= exponent_sign;
    Some(real)
}

impl Real {
    fn value(self) -> i32 {
        if let Some(error) = self.error {
            return error;
        }
        let mut number = self.number;
        if number == 0 {
            return 0;
        }
        let exponent = self.exponent + self.shift;
        let integer = self.integer + exponent;
        let mut fraction = self.fraction - exponent;
        if integer > 5 {
            return OVERFLOW;
        }
        if integer < -5 {
            return 0;
        }
        if integer < 0 {
            number /= TENS[(-integer) as usize];
            fraction += integer;
        }
        if fraction == 10 {
            number /= 10;
            fraction -= 1;
        }
        let result = if fraction > 0 {
            let divisor = TENS[fraction as usize];
            if number / divisor > INTEGER_LIMIT {
                0
            } else {
                fixed::div(number, divisor)
            }
        } else {
            number = number.wrapping_mul(TENS[(-fraction) as usize]);
            if number > INTEGER_LIMIT {
                return OVERFLOW;
            }
            number << 16
        };
        result * self.sign
    }

    fn scaled(self) -> (i32, i32) {
        if let Some(error) = self.error {
            return (error, 0);
        }
        let mut number = self.number;
        if number == 0 {
            return (0, 0);
        }
        let mut exponent = self.exponent + self.shift + self.integer;
        let fraction = self.fraction + self.integer;
        let (result, scaling) = if fraction <= 5 {
            if number > INTEGER_LIMIT {
                (fixed::div(number, 10), exponent - fraction + 1)
            } else {
                if exponent > 0 {
                    let digits = exponent.min(5);
                    let shift = digits - fraction;
                    if shift > 0 {
                        exponent -= digits;
                        number *= TENS[shift as usize];
                        if number > INTEGER_LIMIT {
                            number /= 10;
                            exponent += 1;
                        }
                    } else {
                        exponent -= fraction;
                    }
                } else {
                    exponent -= fraction;
                }
                (number << 16, exponent)
            }
        } else if number / TENS[fraction as usize - 5] > INTEGER_LIMIT {
            (
                fixed::div(number, TENS[fraction as usize - 4]),
                exponent - 4,
            )
        } else {
            (
                fixed::div(number, TENS[fraction as usize - 5]),
                exponent - 5,
            )
        };
        (result * self.sign, scaling)
    }
}

fn integer(data: &[u8], at: &mut usize, first: u8) -> Option<i32> {
    let value = match first {
        32..=246 => i32::from(first) - 139,
        247..=250 => (i32::from(first) - 247) * 256 + i32::from(*data.get(*at)?) + 108,
        251..=254 => -(i32::from(first) - 251) * 256 - i32::from(*data.get(*at)?) - 108,
        28 => i32::from(be::i16(data, *at)?),
        29 => be::i32(data, *at)?,
        _ => return None,
    };
    *at += match first {
        247..=254 => 1,
        28 => 2,
        29 => 4,
        _ => 0,
    };
    Some(value)
}

fn dynamic(data: &[u8], at: &mut usize) -> Option<(i32, i32)> {
    let first = *data.get(*at)?;
    *at += 1;
    if first == 30 {
        return Some(real(data, at)?.scaled());
    }
    if !matches!(first, 28 | 29 | 32..=254) {
        return None;
    }
    let number = integer(data, at, first)?;
    if number <= INTEGER_LIMIT {
        return Some((number << 16, 0));
    }
    let digits = (5..10).find(|&digits| number < TENS[digits]).unwrap_or(10);
    let scaling = if number - TENS[digits - 5] > INTEGER_LIMIT {
        digits - 4
    } else {
        digits - 5
    };
    Some((fixed::div(number, TENS[scaling]), scaling as i32))
}

#[derive(Clone, Copy)]
struct Matrix {
    elements: [i32; 6],
    scale: i32,
}

fn degenerate(elements: &[i32; 6]) -> bool {
    let [mut xx, mut yx, mut xy, mut yy, ..] = elements.map(i64::from);
    let value = xx.abs() | yx.abs() | xy.abs() | yy.abs();
    if value == 0 || value > 0x7FFF_FFFF {
        return true;
    }
    let shift = 31 - (value as i32).leading_zeros() as i32 - 12;
    if shift > 0 {
        xx >>= shift;
        xy >>= shift;
        yx >>= shift;
        yy >>= shift;
    }
    32 * (xx * yy - xy * yx).abs() <= xx * xx + xy * xy + yx * yx + yy * yy
}

fn matrix(data: &[u8], mut at: usize) -> Option<Matrix> {
    let mut values = [0; 6];
    let mut scalings = [0; 6];
    let mut most = i32::MIN;
    let mut least = i32::MAX;
    for (value, scaling) in values.iter_mut().zip(&mut scalings) {
        let (number, factor) = dynamic(data, &mut at)?;
        if number != 0 {
            most = most.max(factor);
            least = least.min(factor);
        }
        *value = number;
        *scaling = factor;
    }
    if !(-9..=0).contains(&most) || most - least < 0 || most - least > 9 {
        return None;
    }
    for (value, scaling) in values.iter_mut().zip(scalings) {
        if *value == 0 {
            continue;
        }
        let divisor = TENS[(most - scaling) as usize];
        let half = divisor >> 1;
        *value = if *value < 0 {
            if i32::MIN + half < *value {
                (*value - half) / divisor
            } else {
                i32::MIN / divisor
            }
        } else if i32::MAX - half > *value {
            (*value + half) / divisor
        } else {
            i32::MAX / divisor
        };
    }
    if degenerate(&values) {
        return None;
    }
    Some(Matrix {
        elements: values,
        scale: TENS[(-most) as usize],
    })
}

impl Matrix {
    fn normalize(self) -> Matrix {
        let mut elements = self.elements;
        let mut scale = self.scale;
        let factor = if elements[3] == 0 {
            elements[1].wrapping_abs()
        } else {
            elements[3].wrapping_abs()
        };
        if factor != fixed::ONE {
            scale = fixed::div(scale, factor);
            for value in &mut elements {
                *value = fixed::div(*value, factor);
            }
        }
        elements[4] >>= 16;
        elements[5] >>= 16;
        Matrix { elements, scale }
    }
}

fn combine(a: &[i32; 6], b: &[i32; 6], scale: i32) -> [i32; 6] {
    let scale = scale << 16;
    let product = |x, y| fixed::mul_div(x, y, scale);
    [
        product(a[0], b[0]).wrapping_add(product(a[2], b[1])),
        product(a[1], b[0]).wrapping_add(product(a[3], b[1])),
        product(a[0], b[2]).wrapping_add(product(a[2], b[3])),
        product(a[1], b[2]).wrapping_add(product(a[3], b[3])),
        product(b[4], a[0]).wrapping_add(product(b[5], a[2])),
        product(b[4], a[1]).wrapping_add(product(b[5], a[3])),
    ]
}

#[derive(Default)]
struct Dict {
    charstrings: Option<usize>,
    private: Option<(usize, usize)>,
    fonts: Option<usize>,
    select: Option<usize>,
    matrix: Option<Matrix>,
    store: Option<usize>,
    subrs: Option<usize>,
    charset: Option<usize>,
    vsindex: u16,
}

fn dict(data: &[u8], store: Option<Store>) -> Option<Dict> {
    let mut dict = Dict::default();
    let mut stack = Stack::new();
    let mut at = 0;
    let mut mark = 0;
    while at < data.len() {
        let first = data[at];
        at += 1;
        let operator = match first {
            28 | 29 | 32..=254 => {
                stack.push(integer(data, &mut at, first)?, false)?;
                continue;
            }
            30 => {
                stack.push(real(data, &mut at)?.value(), true)?;
                continue;
            }
            12 => {
                let second = *data.get(at)?;
                at += 1;
                if !matches!(second, 0..=9 | 10..=14 | 17..=23 | 30..=38) {
                    stack.top = 0;
                    continue;
                }
                1200 + u16::from(second)
            }
            0..=11 | 13..=21 | 24 | 22 | 23 => u16::from(first),
            _ => {
                stack.top = 0;
                continue;
            }
        };
        match operator {
            22 | 23 => {
                let store = store?;
                if operator == 22 {
                    dict.vsindex = u16::try_from(stack.int(0)?).unwrap_or(0);
                    store.scalars(dict.vsindex)?;
                } else {
                    stack.blend(&store.scalars(dict.vsindex)?)?;
                    continue;
                }
            }
            1207 => {
                stack.top = 0;
                if let Some(found) = matrix(data, mark) {
                    dict.matrix = Some(found);
                }
                continue;
            }
            _ => {}
        }
        let offset = |stack: &mut Stack| {
            stack
                .pop_int()
                .and_then(|value| usize::try_from(value).ok())
        };
        match operator {
            15 => dict.charset = Some(offset(&mut stack)?),
            17 => dict.charstrings = Some(offset(&mut stack)?),
            18 => {
                let len = usize::try_from(stack.int(0)?).ok()?;
                let start = usize::try_from(stack.int(1)?).ok()?;
                dict.private = Some((start, start.checked_add(len)?));
            }
            19 => dict.subrs = Some(offset(&mut stack)?),
            24 => dict.store = Some(offset(&mut stack)?),
            1236 => dict.fonts = Some(offset(&mut stack)?),
            1237 => dict.select = Some(offset(&mut stack)?),
            _ => {}
        }
        stack.top = 0;
        mark = at;
    }
    Some(dict)
}

fn select(data: &[u8], glyph: u16) -> Option<u16> {
    let glyph = u32::from(glyph);
    match be::u8(data, 0)? {
        0 => be::u8(data, 1 + glyph as usize).map(u16::from),
        3 => {
            let count = usize::from(be::u16(data, 1)?);
            let first = |index: usize| be::u16(data, 3 + index * 3).map(u32::from);
            let found = search(count, glyph, first)?;
            be::u8(data, 3 + found * 3 + 2).map(u16::from)
        }
        4 => {
            let count = be::u32(data, 1)? as usize;
            let first = |index: usize| be::u32(data, 5 + index * 6);
            let found = search(count, glyph, first)?;
            be::u16(data, 5 + found * 6 + 4)
        }
        _ => None,
    }
}

fn search(count: usize, glyph: u32, first: impl Fn(usize) -> Option<u32>) -> Option<usize> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = usize::midpoint(low, high);
        match first(middle)?.cmp(&glyph) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => return Some(middle),
        }
    }
    let found = low.saturating_sub(1);
    (found < count).then_some(found)
}

struct Font<'a> {
    table: &'a [u8],
    top: Dict,
    charstrings: Index<'a>,
    globals: Index<'a>,
    fonts: Index<'a>,
}

fn font(table: &[u8], wide: bool) -> Option<Font<'_>> {
    let (top, globals) = if wide {
        let header = usize::from(be::u8(table, 2)?);
        let len = usize::from(be::u16(table, 3)?);
        let top = table.get(header..header + len)?;
        let globals = Index::read(table.get(header + len..)?, true)?.0;
        (top, globals)
    } else {
        let header = usize::from(be::u8(table, 2)?);
        let (_, names) = Index::read(table.get(header..)?, false)?;
        let (tops, size) = Index::read(table.get(header + names..)?, false)?;
        let strings = header + names + size;
        let (_, size) = Index::read(table.get(strings..)?, false)?;
        let globals = Index::read(table.get(strings + size..)?, false)?.0;
        (tops.get(0)?, globals)
    };
    let top = dict(top, None)?;
    let index = |offset: Option<usize>| match offset {
        Some(offset) => {
            Index::read(table.get(offset..).unwrap_or_default(), wide).map(|found| found.0)
        }
        None => Some(Index::default()),
    };
    Some(Font {
        charstrings: index(top.charstrings)?,
        fonts: index(top.fonts)?,
        top,
        table,
        globals,
    })
}

struct Sink<'a> {
    path: &'a mut Path,
    matrix: Option<[i32; 6]>,
    scale: Option<i32>,
    open: bool,
    start: Option<[i32; 2]>,
    pending: Pending,
}

#[derive(Clone, Copy)]
enum Pending {
    Empty,
    Move([i32; 2]),
    Line([i32; 2]),
    Curve([i32; 6]),
}

fn float(value: i32) -> f32 {
    value as f32 * (1.0 / 65536.0)
}

impl Sink<'_> {
    fn transform(&self, x: i32, y: i32) -> [i32; 2] {
        let x = fixed::mul(x, 0x400) >> 10;
        let y = fixed::mul(y, 0x400) >> 10;
        let [x, y] = match self.matrix {
            Some([xx, yx, xy, yy, dx, dy]) => [
                fixed::mul(xx, x)
                    .wrapping_add(fixed::mul(xy, y))
                    .wrapping_add(dx),
                fixed::mul(yx, x)
                    .wrapping_add(fixed::mul(yy, y))
                    .wrapping_add(dy),
            ],
            None => [x, y],
        };
        match self.scale {
            Some(scale) => [fixed::mul(x, scale) << 10, fixed::mul(y, scale) << 10],
            None => [x << 16, y << 16],
        }
    }

    fn flush(&mut self, closing: bool) {
        match std::mem::replace(&mut self.pending, Pending::Empty) {
            Pending::Empty => {}
            Pending::Move(point) => {
                if !closing {
                    self.open = true;
                    self.path.move_to(point.map(float));
                    self.start = Some(point);
                }
            }
            Pending::Line(point) => {
                if !closing || self.start != Some(point) {
                    self.path.line_to(point.map(float));
                }
            }
            Pending::Curve([a, b, c, d, e, f]) => {
                self.path.curve_to(
                    [float(a), float(b)],
                    [float(c), float(d)],
                    [float(e), float(f)],
                );
            }
        }
    }

    fn move_to(&mut self, x: i32, y: i32) {
        self.pending = Pending::Move(self.transform(x, y));
    }

    fn line_to(&mut self, x: i32, y: i32) {
        let point = self.transform(x, y);
        let target = match self.pending {
            Pending::Empty => None,
            Pending::Move(target) | Pending::Line(target) => Some(target),
            Pending::Curve([.., x, y]) => Some([x, y]),
        };
        if target == Some(point) {
            return;
        }
        self.flush(false);
        self.pending = Pending::Line(point);
    }

    fn curve_to(&mut self, points: [i32; 6]) {
        let [a, b] = self.transform(points[0], points[1]);
        let [c, d] = self.transform(points[2], points[3]);
        let [e, f] = self.transform(points[4], points[5]);
        self.flush(false);
        self.pending = Pending::Curve([a, b, c, d, e, f]);
    }

    fn close(&mut self) {
        self.flush(true);
        if self.open {
            self.path.close();
            self.open = false;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    DxDy,
    XDy,
    DxY,
    DxInitialY,
    Larger,
    DxMaybeDy(bool),
    MaybeDxDy(bool),
}

struct Variation<'a> {
    store: Store<'a>,
    scalars: Vec<i32>,
}

struct Evaluator<'a, 'b> {
    font: &'a Font<'a>,
    subrs: Index<'a>,
    variation: Option<Variation<'a>>,
    sink: Sink<'b>,
    stack: Stack,
    index: usize,
    open: bool,
    flexing: bool,
    width: bool,
    stems: usize,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy)]
struct Level {
    depth: u32,
    seac: bool,
}

impl Level {
    fn deeper(self) -> Level {
        Level {
            depth: self.depth + 1,
            ..self
        }
    }
}

impl<'a> Evaluator<'a, '_> {
    fn reset(&mut self) {
        self.stack.top = 0;
        self.index = 0;
    }

    fn ensure_open(&mut self) {
        if !self.open {
            self.sink.move_to(0, 0);
            self.open = true;
        }
    }

    fn line(&mut self) {
        self.ensure_open();
        self.sink.line_to(self.x, self.y);
    }

    fn curves(&mut self, modes: &[Mode]) {
        let (initial_x, initial_y) = (self.x, self.y);
        let mut points = [0; 4];
        let mut count = 0;
        self.ensure_open();
        for &mode in modes {
            let at = self.index;
            let used = match mode {
                Mode::DxDy => {
                    self.x = self.x.wrapping_add(self.stack.fixed(at));
                    self.y = self.y.wrapping_add(self.stack.fixed(at + 1));
                    2
                }
                Mode::XDy => {
                    self.y = self.y.wrapping_add(self.stack.fixed(at));
                    1
                }
                Mode::DxY => {
                    self.x = self.x.wrapping_add(self.stack.fixed(at));
                    1
                }
                Mode::DxInitialY => {
                    self.x = self.x.wrapping_add(self.stack.fixed(at));
                    self.y = initial_y;
                    1
                }
                Mode::Larger => {
                    let delta = self.stack.fixed(at);
                    if self.x.wrapping_sub(initial_x).wrapping_abs()
                        > self.y.wrapping_sub(initial_y).wrapping_abs()
                    {
                        self.x = self.x.wrapping_add(delta);
                        self.y = initial_y;
                    } else {
                        self.y = self.y.wrapping_add(delta);
                        self.x = initial_x;
                    }
                    1
                }
                Mode::DxMaybeDy(both) => {
                    self.x = self.x.wrapping_add(self.stack.fixed(at));
                    if both {
                        self.y = self.y.wrapping_add(self.stack.fixed(at + 1));
                        2
                    } else {
                        1
                    }
                }
                Mode::MaybeDxDy(both) => {
                    self.y = self.y.wrapping_add(self.stack.fixed(at));
                    if both {
                        self.x = self.x.wrapping_add(self.stack.fixed(at + 1));
                        2
                    } else {
                        1
                    }
                }
            };
            self.index += used;
            if count == 2 {
                self.sink
                    .curve_to([points[0], points[1], points[2], points[3], self.x, self.y]);
                count = 0;
            } else {
                points[count * 2] = self.x;
                points[count * 2 + 1] = self.y;
                count += 1;
            }
        }
    }

    fn run(&mut self, data: &[u8], level: Level) -> Option<bool> {
        if level.depth > NESTING {
            return None;
        }
        let mut at = 0;
        let mut ended = false;
        while at < data.len() {
            let first = data[at];
            at += 1;
            match first {
                28 | 32..=254 => {
                    let value = integer(data, &mut at, first)?;
                    self.stack.push(value, false)?;
                }
                255 => {
                    let value = be::i32(data, at)?;
                    at += 4;
                    self.stack.push(value, true)?;
                }
                _ => {
                    let operator = if first == 12 {
                        let Some(&second) = data.get(at) else {
                            self.reset();
                            continue;
                        };
                        at += 1;
                        1200 + u16::from(second)
                    } else {
                        u16::from(first)
                    };
                    if !matches!(
                        operator,
                        1 | 3..=8 | 10 | 11 | 13..=16 | 18..=27 | 29..=31
                            | 1200..=1202 | 1206 | 1207 | 1212 | 1216 | 1217 | 1233..=1237
                    ) {
                        self.reset();
                        continue;
                    }
                    ended |= operator == 14;
                    if !self.operate(operator, data, &mut at, level)? {
                        break;
                    }
                }
            }
        }
        Some(ended)
    }

    fn read_width(&mut self) {
        self.width = true;
    }

    fn stems(&mut self) -> usize {
        let odd = self.stack.top & 1 != 0;
        let len = if odd && !self.width {
            self.read_width();
            self.stack.top - 1
        } else {
            self.stack.top
        };
        self.width = true;
        len
    }

    fn operate(
        &mut self,
        operator: u16,
        data: &[u8],
        at: &mut usize,
        level: Level,
    ) -> Option<bool> {
        match operator {
            1235 => {
                self.curves(&[Mode::DxDy; 6]);
                self.reset();
            }
            1234 => {
                self.curves(&[
                    Mode::DxY,
                    Mode::DxDy,
                    Mode::DxY,
                    Mode::DxY,
                    Mode::DxInitialY,
                    Mode::DxY,
                ]);
                self.reset();
            }
            1236 => {
                self.curves(&[
                    Mode::DxDy,
                    Mode::DxDy,
                    Mode::DxY,
                    Mode::DxY,
                    Mode::DxDy,
                    Mode::DxInitialY,
                ]);
                self.reset();
            }
            1237 => {
                self.curves(&[
                    Mode::DxDy,
                    Mode::DxDy,
                    Mode::DxDy,
                    Mode::DxDy,
                    Mode::DxDy,
                    Mode::Larger,
                ]);
                self.reset();
            }
            15 => {
                let index = u16::try_from(self.stack.pop_int()?).ok()?;
                let variation = self.variation.as_mut()?;
                variation.scalars = variation.store.scalars(index)?;
            }
            16 => {
                self.stack.blend(&self.variation.as_ref()?.scalars)?;
            }
            11 => return Some(false),
            14 => {
                let len = self.stack.top;
                if (len == 1 || len == 5) && !self.width {
                    self.read_width();
                }
                self.width = true;
                if len > 1 {
                    self.seac(false, level)?;
                }
                return Some(false);
            }
            1 | 3 | 18 | 23 => {
                let len = self.stems();
                self.stems += len / 2;
                self.reset();
            }
            19 | 20 => {
                let len = self.stems();
                self.stems += len / 2;
                let count = self.stems.div_ceil(8);
                data.get(*at..*at + count)?;
                *at += count;
                self.reset();
            }
            21 => {
                if self.stack.top > 2 && !self.width {
                    self.read_width();
                }
                self.width = true;
                if !self.flexing {
                    let dy = self.stack.pop_fixed()?;
                    let dx = self.stack.pop_fixed()?;
                    self.x = self.x.wrapping_add(dx);
                    self.y = self.y.wrapping_add(dy);
                    self.moved();
                    self.reset();
                }
            }
            22 | 4 => {
                if self.stack.top > 1 && !self.width {
                    self.read_width();
                }
                self.width = true;
                if self.flexing {
                    self.stack.push(0, false)?;
                    if operator == 4 {
                        let top = self.stack.top;
                        if top < 2 {
                            return None;
                        }
                        self.stack.values.swap(top - 1, top - 2);
                        self.stack.real.swap(top - 1, top - 2);
                    }
                } else {
                    let delta = self.stack.pop_fixed()?;
                    if operator == 22 {
                        self.x = self.x.wrapping_add(delta);
                    } else {
                        self.y = self.y.wrapping_add(delta);
                    }
                    self.moved();
                    self.reset();
                }
            }
            5 => {
                let mut index = 0;
                while index < self.stack.top {
                    let [dx, dy] = self.stack.array::<2>(index);
                    self.x = self.x.wrapping_add(dx);
                    self.y = self.y.wrapping_add(dy);
                    self.line();
                    index += 2;
                }
                self.reset();
            }
            6 | 7 => {
                let mut horizontal = operator == 6;
                for index in 0..self.stack.top {
                    let delta = self.stack.fixed(index);
                    if horizontal {
                        self.x = self.x.wrapping_add(delta);
                    } else {
                        self.y = self.y.wrapping_add(delta);
                    }
                    horizontal = !horizontal;
                    self.line();
                }
                self.reset();
            }
            27 | 26 => {
                let all = self.stack.top;
                let count = all & !2;
                self.index = all - count;
                while self.index < count {
                    if (count - self.index) & 1 != 0 {
                        let delta = self.stack.fixed(self.index);
                        if operator == 27 {
                            self.y = self.y.wrapping_add(delta);
                        } else {
                            self.x = self.x.wrapping_add(delta);
                        }
                        self.index += 1;
                    }
                    if operator == 27 {
                        self.curves(&[Mode::DxY, Mode::DxDy, Mode::DxY]);
                    } else {
                        self.curves(&[Mode::XDy, Mode::DxDy, Mode::XDy]);
                    }
                }
                self.reset();
            }
            31 | 30 => {
                let all = self.stack.top;
                let count = all & !2;
                let mut horizontal = operator == 31;
                self.index = all - count;
                while self.index < count {
                    let last = count - self.index == 5;
                    if horizontal {
                        self.curves(&[Mode::DxY, Mode::DxDy, Mode::MaybeDxDy(last)]);
                    } else {
                        self.curves(&[Mode::XDy, Mode::DxDy, Mode::DxMaybeDy(last)]);
                    }
                    horizontal = !horizontal;
                }
                self.reset();
            }
            8 | 24 => {
                while self.stack.top.saturating_sub(self.index) >= 6 {
                    self.curves(&[Mode::DxDy; 3]);
                }
                if operator == 24 {
                    let [dx, dy] = self.stack.array::<2>(self.index);
                    self.x = self.x.wrapping_add(dx);
                    self.y = self.y.wrapping_add(dy);
                    self.line();
                }
                self.reset();
            }
            25 => {
                while self.stack.top.saturating_sub(self.index) > 6 {
                    let [dx, dy] = self.stack.array::<2>(self.index);
                    self.x = self.x.wrapping_add(dx);
                    self.y = self.y.wrapping_add(dy);
                    self.line();
                    self.index += 2;
                }
                while self.stack.top.saturating_sub(self.index) >= 6 {
                    self.curves(&[Mode::DxDy; 3]);
                }
                self.reset();
            }
            10 | 29 => {
                let index = self.stack.pop_int()?;
                let subrs = if operator == 10 {
                    self.subrs
                } else {
                    self.font.globals
                };
                let data = subrs.get(usize::try_from(index.wrapping_add(subrs.bias())).ok()?)?;
                self.run(data, level.deeper())?;
            }
            1206 => self.seac(true, level)?,
            1201 | 1202 => self.reset(),
            1212 => {
                let b = self.stack.pop()?;
                let a = self.stack.pop()?;
                let quotient = fixed::div(self.stack.fixed(a), self.stack.fixed(b));
                if !self.stack.real[a] {
                    self.stack.int(a)?;
                }
                self.stack.push(quotient, true)?;
            }
            1216 => {
                let index = self.stack.pop_int()?;
                let count = usize::try_from(self.stack.pop_int()?).ok()?;
                match (index, count) {
                    (0, 3) => {
                        self.flexing = false;
                        self.ensure_open();
                        self.flex()?;
                    }
                    (1, 0) => self.flexing = true,
                    (12 | 13, _) => self.reset(),
                    _ => self.stack.top = self.stack.top.saturating_sub(count),
                }
            }
            _ => {}
        }
        Some(true)
    }

    fn moved(&mut self) {
        if self.open {
            self.sink.close();
        } else {
            self.open = true;
        }
        self.sink.move_to(self.x, self.y);
    }

    fn flex(&mut self) -> Option<()> {
        let mut values = [0; 17];
        for value in values.iter_mut().rev() {
            *value = self.stack.pop_fixed()?;
        }
        let [
            rpx,
            rpy,
            b1x,
            b1y,
            b2x,
            b2y,
            p2x,
            p2y,
            b3x,
            b3y,
            b4x,
            b4y,
            p3x,
            p3y,
            _,
            fx,
            fy,
        ] = values;
        self.reset();
        for value in [
            b1x.wrapping_add(rpx),
            b1y.wrapping_add(rpy),
            b2x,
            b2y,
            p2x,
            p2y,
        ] {
            self.stack.push(value, true)?;
        }
        self.curves(&[Mode::DxDy; 3]);
        self.reset();
        for value in [b3x, b3y, b4x, b4y, p3x, p3y] {
            self.stack.push(value, true)?;
        }
        self.curves(&[Mode::DxDy; 3]);
        self.reset();
        self.stack.push(fx, true)?;
        self.stack.push(fy, true)
    }

    fn seac(&mut self, explicit: bool, level: Level) -> Option<()> {
        if level.seac {
            return None;
        }
        let accent = self.stack.pop_int()?;
        let base = self.stack.pop_int()?;
        let [base, accent] = self.components(base, accent)?;
        let dy = self.stack.pop_fixed()?;
        let dx = self.stack.pop_fixed()?;
        if self.stack.top != 0 && !self.width {
            self.stack.pop_fixed()?;
            self.width = true;
        }
        let width = self.width;
        let origin = if explicit { [0, 0] } else { [self.x, self.y] };
        let mut parts = [(base, origin), (accent, [dx, dy])];
        if !explicit {
            parts.swap(0, 1);
        }
        for (data, [x, y]) in parts {
            self.reset();
            self.width = false;
            self.stems = 0;
            self.x = x;
            self.y = y;
            self.run(
                data,
                Level {
                    depth: level.depth + 1,
                    seac: true,
                },
            )?;
        }
        self.width = width;
        Some(())
    }

    fn components(&self, base: i32, accent: i32) -> Option<[&'a [u8]; 2]> {
        let count = self.font.charstrings.count;
        let charset = self.font.top.charset.unwrap_or(0);
        let glyph = |code: i32| {
            let sid = u16::from(*STANDARD.get(usize::try_from(code).ok()?)?);
            charset_glyph(self.font.table, charset, count, sid)
        };
        let accent = glyph(accent)?;
        let base = glyph(base)?;
        Some([
            self.font.charstrings.get(usize::from(base))?,
            self.font.charstrings.get(usize::from(accent))?,
        ])
    }
}

fn charset_glyph(table: &[u8], offset: usize, count: usize, sid: u16) -> Option<u16> {
    if offset == 0 {
        return (sid <= 228).then_some(sid);
    }
    if offset < 3 {
        return None;
    }
    if sid == 0 {
        return Some(0);
    }
    let format = be::u8(table, offset)?;
    if format == 0 {
        for glyph in 1..count {
            if be::u16(table, offset + 1 + (glyph - 1) * 2)? == sid {
                return u16::try_from(glyph).ok();
            }
        }
        return None;
    }
    let wide = match format {
        1 => false,
        2 => true,
        _ => return None,
    };
    let mut glyph = 1u32;
    let mut at = offset + 1;
    while (glyph as usize) < count {
        let first = u32::from(be::u16(table, at)?);
        let left = if wide {
            u32::from(be::u16(table, at + 2)?)
        } else {
            u32::from(be::u8(table, at + 2)?)
        };
        at += if wide { 4 } else { 3 };
        let sid = u32::from(sid);
        if first <= sid && sid <= first + left {
            return u16::try_from(glyph + sid - first).ok();
        }
        glyph += left + 1;
    }
    None
}

pub(crate) fn outline(
    data: &[u8],
    tables: &Tables,
    glyph: u16,
    size: f32,
    path: &mut Path,
) -> Option<()> {
    let (table, wide) = match tables.table(data, Tag::Cff2) {
        Some(table) => (table, true),
        None => (tables.table(data, Tag::Cff)?, false),
    };
    tables.table(data, Tag::Hmtx)?;
    let font = font(table, wide)?;
    let charstring = font.charstrings.get(usize::from(glyph))?;
    let fd = font
        .top
        .select
        .and_then(|offset| select(table.get(offset..).unwrap_or_default(), glyph))
        .unwrap_or(0);
    let (private, sub_matrix) = if font.fonts.count == 0 {
        let (start, end) = font.top.private.unwrap_or((0, 0));
        (start..end, None)
    } else {
        let parsed = dict(font.fonts.get(usize::from(fd))?, None)?;
        let (start, end) = parsed.private?;
        (start..end, parsed.matrix)
    };
    let store = match font.top.store.filter(|_| wide) {
        Some(offset) => Some(Store::new(
            table.get(offset.checked_add(2)?..)?,
            tables.coordinates(),
        )),
        None => None,
    };
    let private_dict = dict(table.get(private.clone())?, store)?;
    let subrs = match private_dict.subrs {
        Some(offset) => {
            Index::read(
                table
                    .get(private.start.checked_add(offset)?..)
                    .unwrap_or_default(),
                wide,
            )?
            .0
        }
        None => Index::default(),
    };
    let units = i32::from(tables.units_per_em());
    let mut scale = (units > 0).then(|| fixed::div((size * 64.0) as i32, units));
    let matrix = match (font.top.matrix.map(Matrix::normalize), sub_matrix) {
        (Some(top), Some(sub)) => {
            let scaling = if top.scale > 1 && sub.scale > 1 {
                top.scale.min(sub.scale)
            } else {
                1
            };
            Some(
                Matrix {
                    elements: combine(&top.elements, &sub.elements, scaling),
                    scale: fixed::mul_div(sub.scale, top.scale, scaling),
                }
                .normalize(),
            )
        }
        (Some(top), None) => Some(top),
        (None, sub) => sub.map(Matrix::normalize),
    };
    let matrix = matrix.and_then(|matrix| {
        if matrix.scale != units {
            scale = Some(fixed::mul_div(
                scale.unwrap_or(64 << 16),
                units,
                matrix.scale,
            ));
        }
        (matrix.elements != IDENTITY).then_some(matrix.elements)
    });
    let variation = match store {
        Some(store) => Some(Variation {
            store,
            scalars: store.scalars(private_dict.vsindex)?,
        }),
        None => None,
    };
    let mut evaluator = Evaluator {
        font: &font,
        subrs,
        variation,
        sink: Sink {
            path,
            matrix,
            scale,
            open: false,
            start: None,
            pending: Pending::Empty,
        },
        stack: Stack::new(),
        index: 0,
        open: false,
        flexing: false,
        width: false,
        stems: 0,
        x: 0,
        y: 0,
    };
    let level = Level {
        depth: 0,
        seac: false,
    };
    let ended = evaluator.run(charstring, level)?;
    if !ended {
        evaluator.operate(14, &[], &mut 0, level)?;
    }
    if evaluator.open {
        evaluator.sink.close();
    }
    evaluator.sink.close();
    Some(())
}

#[cfg(test)]
mod tests {
    use super::Stack;
    use crate::fixed::ONE;

    fn stack(values: &[i32]) -> Stack {
        let mut stack = Stack::new();
        for &value in values {
            stack.push(value, false).unwrap();
        }
        stack
    }

    #[test]
    fn blend_adds_the_scaled_deltas_of_each_value() {
        let mut stack = stack(&[7, 100, 200, 10, 20, -30, 40, 2]);
        stack.blend(&[ONE / 2, ONE]).unwrap();
        assert_eq!(stack.array(0), [7, 125, 225].map(|value| value * ONE));
        assert_eq!(stack.top, 3);
    }

    #[test]
    fn blend_without_scalars_keeps_the_values() {
        let mut stack = stack(&[100, 200, 2]);
        stack.blend(&[]).unwrap();
        assert_eq!(stack.array(0), [100, 200].map(|value| value * ONE));
    }

    #[test]
    fn blend_of_more_values_than_the_stack_holds_fails() {
        assert_eq!(stack(&[100, 10, 2]).blend(&[ONE]), None);
    }
}
