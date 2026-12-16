use super::be;
use super::face::{Tables, Tag};
use super::mask::Placement;
use super::sfnt;

const APPLE: &str = "Apple Color Emoji";
const WEIGHTS: usize = 64;
const SUPPORT: f32 = 2.0;

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Alpha(u8),
    Packed(u8),
    Color,
    Png,
}

impl Format {
    fn channels(self) -> usize {
        match self {
            Format::Alpha(_) | Format::Packed(_) => 1,
            Format::Color | Format::Png => 4,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Location {
    format: u8,
    flags: u8,
    offset: usize,
    size: usize,
    ppem: u16,
    depth: u8,
    width: u8,
    height: u8,
    x: i8,
    y: i8,
}

impl Location {
    fn metrics(&mut self, data: &[u8], at: usize, big: bool) -> Option<()> {
        self.height = be::u8(data, at)?;
        self.width = be::u8(data, at + 1)?;
        if big || self.flags & 2 == 0 {
            self.x = be::u8(data, at + 2)?.cast_signed();
            self.y = be::u8(data, at + 3)?.cast_signed();
        }
        Some(())
    }
}

struct Glyph<'a> {
    format: Format,
    ppem: u16,
    width: usize,
    height: usize,
    left: i32,
    top: i32,
    data: &'a [u8],
}

struct Strikes<'a> {
    table: &'a [u8],
    data: &'a [u8],
    sbix: bool,
    apple: bool,
    units_per_em: u16,
}

fn sbix_range(table: &[u8], strike: usize, glyph: u16, depth: u8) -> Option<(usize, usize)> {
    if depth > 1 {
        return None;
    }
    let at = strike + 4 + usize::from(glyph) * 4;
    let start = be::u32(table, at)? as usize;
    let end = be::u32(table, at + 4)? as usize;
    if end <= start {
        return None;
    }
    let (start, end) = (start + strike, end + strike);
    match table.get(start + 4..start + 8)? {
        b"dupe" => sbix_range(table, strike, be::u16(table, start + 8)?, depth + 1),
        b"png " => Some((start, end)),
        _ => None,
    }
}

impl<'a> Strikes<'a> {
    fn read(data: &'a [u8], tables: &Tables) -> Option<Strikes<'a>> {
        let units_per_em = tables
            .table(data, Tag::Head)
            .map_or(1, |head| be::u16(head, 18).unwrap_or(0));
        if let Some(sbix) = tables.table(data, Tag::Sbix) {
            let apple = tables
                .table(data, Tag::Name)
                .and_then(sfnt::family)
                .is_some_and(|family| family == APPLE);
            return Some(Strikes {
                table: sbix,
                data: sbix,
                sbix: true,
                apple,
                units_per_em,
            });
        }
        Some(Strikes {
            table: tables.table(data, Tag::Cblc)?,
            data: tables.table(data, Tag::Cbdt)?,
            sbix: false,
            apple: false,
            units_per_em,
        })
    }

    fn count(&self) -> usize {
        be::u32(self.table, 4).unwrap_or(0) as usize
    }

    fn strike(&self, index: usize) -> Option<usize> {
        if self.sbix {
            Some(be::u32(self.table, 8 + index * 4)? as usize)
        } else {
            Some(8 + index * 48)
        }
    }

    fn ppem(&self, strike: usize) -> u16 {
        if self.sbix {
            be::u16(self.table, strike).unwrap_or(0)
        } else {
            be::u8(self.table, strike + 45).map_or(0, u16::from)
        }
    }

    fn contains(&self, strike: usize, glyph: u16) -> bool {
        if self.sbix {
            return sbix_range(self.table, strike, glyph, 0).is_some();
        }
        self.subtable(strike, glyph).is_some()
    }

    fn subtable(&self, strike: usize, glyph: u16) -> Option<(u16, usize)> {
        let table = self.table;
        if glyph < be::u16(table, strike + 40)? || glyph > be::u16(table, strike + 42)? {
            return None;
        }
        let array = be::u32(table, strike)? as usize;
        for index in 0..be::u32(table, strike + 8)? as usize {
            let at = array + index * 8;
            let first = be::u16(table, at)?;
            if glyph < first {
                return None;
            }
            if glyph <= be::u16(table, at + 2)? {
                return Some((first, array + be::u32(table, at + 4)? as usize));
            }
        }
        None
    }

    fn nearest(&self, ppem: u16, glyph: u16) -> Option<usize> {
        let mut best = None;
        for index in 0..self.count() {
            let Some(strike) = self.strike(index) else {
                continue;
            };
            if !self.contains(strike, glyph) {
                continue;
            }
            best = Some(strike);
            if self.ppem(strike) >= ppem {
                return best;
            }
        }
        best
    }

    fn locate(&self, strike: usize, glyph: u16) -> Option<Location> {
        let table = self.table;
        if self.sbix {
            let (start, end) = sbix_range(table, strike, glyph, 0)?;
            return Some(Location {
                format: 0xFF,
                flags: 1,
                offset: start + 8,
                size: (end - start).checked_sub(8)?,
                ppem: be::u16(table, strike)?,
                depth: 32,
                x: be::i16(table, start)? as i8,
                y: be::i16(table, start + 2)? as i8,
                ..Location::default()
            });
        }
        let (first, subtable) = self.subtable(strike, glyph)?;
        let index = usize::from(glyph - first);
        let base = subtable + 8;
        let mut location = Location {
            format: be::u16(table, subtable + 2)? as u8,
            flags: be::u8(table, strike + 47)?,
            ppem: u16::from(be::u8(table, strike + 45)?),
            depth: be::u8(table, strike + 46)?,
            ..Location::default()
        };
        let image = be::u32(table, subtable + 4)? as usize;
        match be::u16(table, subtable)? {
            1 => location.offset = image + be::u32(table, base + index * 4)? as usize,
            2 => {
                location.size = be::u32(table, base)? as usize;
                location.offset = image + location.size * index;
                location.metrics(table, base + 4, true)?;
            }
            3 => location.offset = image + usize::from(be::u16(table, base + index * 2)?),
            4 => {
                let (mut low, mut high) = (0, be::u32(table, base)? as usize);
                loop {
                    if low >= high {
                        return None;
                    }
                    let middle = usize::midpoint(low, high);
                    let record = base + 4 + middle * 4;
                    match glyph.cmp(&be::u16(table, record)?) {
                        std::cmp::Ordering::Less => high = middle,
                        std::cmp::Ordering::Greater => low = middle + 1,
                        std::cmp::Ordering::Equal => {
                            let start = usize::from(be::u16(table, record + 2)?);
                            let end = usize::from(be::u16(table, record + 6)?);
                            if end <= start {
                                return None;
                            }
                            location.offset = image + start;
                            location.size = end - start;
                            break;
                        }
                    }
                }
            }
            _ => return None,
        }
        Some(location)
    }

    fn glyph(&self, strike: usize, glyph: u16) -> Option<Glyph<'a>> {
        let mut location = self.locate(strike, glyph)?;
        let data = self.data;
        let depth = usize::from(location.depth);
        let at = location.offset;
        let rows = |location: &Location| {
            (usize::from(location.width) * depth).div_ceil(8) * usize::from(location.height)
        };
        let packed = |location: &Location| {
            (usize::from(location.width) * depth * usize::from(location.height)).div_ceil(8)
        };
        let slice = |start: usize, length: usize| data.get(start..start.checked_add(length)?);
        let (format, bytes) = match location.format {
            0xFF => (Format::Png, slice(at, location.size)?),
            1 | 6 => {
                let big = location.format == 6;
                location.metrics(data, at, big)?;
                let format = if location.depth == 32 {
                    Format::Color
                } else {
                    Format::Alpha(location.depth)
                };
                (
                    format,
                    slice(at + if big { 8 } else { 5 }, rows(&location))?,
                )
            }
            2 | 7 => {
                let big = location.format == 7;
                location.metrics(data, at, big)?;
                (
                    Format::Packed(location.depth),
                    slice(at + if big { 8 } else { 5 }, packed(&location))?,
                )
            }
            5 => (Format::Packed(location.depth), slice(at, location.size)?),
            17 => {
                location.metrics(data, at, false)?;
                (Format::Png, slice(at + 9, be::u32(data, at + 5)? as usize)?)
            }
            18 => {
                location.metrics(data, at, true)?;
                (
                    Format::Png,
                    slice(at + 12, be::u32(data, at + 8)? as usize)?,
                )
            }
            19 => (Format::Png, slice(at + 4, be::u32(data, at)? as usize)?),
            _ => return None,
        };
        let (left, mut top) = (i32::from(location.x), i32::from(location.y));
        let (width, height) = if format == Format::Png {
            let [width, height] = [be::u32(bytes, 16)?, be::u32(bytes, 20)?];
            if self.sbix {
                if top == 0 && self.apple {
                    let scale = f32::from(location.ppem) / f32::from(self.units_per_em);
                    top = (-100.0 * scale).round() as i32;
                }
                top = top.wrapping_add(height as i32);
            }
            (width as usize, height as usize)
        } else {
            (usize::from(location.width), usize::from(location.height))
        };
        Some(Glyph {
            format,
            ppem: location.ppem,
            width,
            height,
            left,
            top,
            data: bytes,
        })
    }
}

fn unpack(bits: u8, source: &[u8], index: usize) -> Option<u8> {
    let byte = *source.get(index * usize::from(bits) / 8)?;
    let shift = 8 - usize::from(bits) - index * usize::from(bits) % 8;
    let mask = (1u8 << bits) - 1;
    Some((byte >> shift & mask) * (u8::MAX / mask))
}

impl Glyph<'_> {
    fn decode(&self, out: &mut Vec<u8>) -> Option<()> {
        let (width, height) = (self.width, self.height);
        let size = width * height * self.format.channels();
        out.clear();
        match self.format {
            Format::Packed(bits @ (1 | 2 | 4)) => {
                for index in 0..size {
                    out.push(unpack(bits, self.data, index)?);
                }
            }
            Format::Alpha(bits @ (1 | 2 | 4)) if width > 0 => {
                let stride = (width * usize::from(bits)).div_ceil(8);
                for row in self.data.chunks(stride).take(height) {
                    for column in 0..width {
                        out.push(unpack(bits, row, column)?);
                    }
                }
            }
            Format::Packed(8) | Format::Alpha(8) | Format::Color => {
                out.extend_from_slice(self.data.get(..size)?);
            }
            Format::Png => {
                let image = dartel_png::decode(self.data)?;
                if image.width as usize != width || image.height as usize != height {
                    return None;
                }
                *out = image.pixels;
            }
            Format::Packed(_) | Format::Alpha(_) => return None,
        }
        (out.len() == size).then_some(())
    }
}

fn mitchell(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        ((16.0 + x * x * (21.0 * x - 36.0)) / 18.0).abs()
    } else if x < 2.0 {
        ((32.0 + x * (-60.0 + x * (36.0 - 7.0 * x))) / 18.0).abs()
    } else {
        0.0
    }
}

struct Taps {
    left: usize,
    weights: [f32; WEIGHTS],
    count: usize,
    inverse: f32,
}

fn taps(length: usize, target: usize) -> Vec<Taps> {
    let ratio = length as f32 / target as f32;
    let stretch = ratio.max(1.0);
    let reach = SUPPORT * stretch;
    let shrink = 1.0 / stretch;
    (0..target)
        .map(|position| {
            let center = (position as f32 + 0.5) * ratio;
            let last = length as i32 - 1;
            let mut left = ((center - reach).floor() as i32).max(0).min(last) as usize;
            let mut right = ((center + reach).ceil() as i32)
                .max(left as i32 + 1)
                .min(length as i32) as usize;
            let center = center - 0.5;
            while right - left > WEIGHTS {
                right -= 1;
                left += 1;
            }
            let mut weights = [0.0; WEIGHTS];
            let mut sum = 0.0;
            for (weight, index) in weights.iter_mut().zip(left..right) {
                *weight = mitchell((index as f32 - center) * shrink);
                sum += *weight;
            }
            Taps {
                left,
                weights,
                count: right - left,
                inverse: 1.0 / sum,
            }
        })
        .collect()
}

const STRIP: usize = 16;

fn accumulate(sums: &mut [f32], color: &[f32], alpha: &[f32], weight: f32) {
    for ((sum, color), alpha) in sums.iter_mut().zip(color).zip(alpha) {
        *sum += color * weight * alpha;
    }
}

fn settle(mut sum: [f32; 4], inverse: f32) -> [u8; 4] {
    if sum[3] != 0.0 {
        let scale = 1.0 / sum[3];
        sum[0] *= scale;
        sum[1] *= scale;
        sum[2] *= scale;
        sum[3] *= inverse;
    }
    sum.map(|value| (value * 255.0) as u8)
}

fn unit(byte: u8) -> f32 {
    f32::from(byte) * (1.0 / 255.0)
}

fn texel<const N: usize>(bytes: &[u8]) -> [f32; 4] {
    if N == 1 {
        [0.0, 0.0, 0.0, unit(bytes[0])]
    } else {
        [
            unit(bytes[0]),
            unit(bytes[1]),
            unit(bytes[2]),
            unit(bytes[3]),
        ]
    }
}

#[derive(Default)]
struct Planes {
    color: Vec<f32>,
    alpha: Vec<f32>,
}

impl Planes {
    fn reserve(&mut self, length: usize) {
        if self.color.len() < length {
            self.color.resize(length, 0.0);
            self.alpha.resize(length, 0.0);
        }
    }

    fn set(&mut self, at: usize, [red, green, blue, alpha]: [f32; 4]) {
        self.color[at..at + 4].copy_from_slice(&[red, green, blue, 1.0]);
        self.alpha[at..at + 4].fill(alpha);
    }

    fn gather(&self, sums: &mut Vec<f32>, taps: &Taps, length: usize) {
        sums.clear();
        sums.resize(length, 0.0);
        for (offset, &weight) in taps.weights[..taps.count].iter().enumerate() {
            let start = (taps.left + offset) * length;
            accumulate(
                sums,
                &self.color[start..][..length],
                &self.alpha[start..][..length],
                weight,
            );
        }
    }
}

#[derive(Default)]
struct Resize {
    strip: Planes,
    scratch: Planes,
    sums: Vec<f32>,
}

impl Resize {
    fn run<const N: usize>(
        &mut self,
        source: &[u8],
        [width, height]: [usize; 2],
        [across, down]: [usize; 2],
        out: &mut Vec<u8>,
    ) {
        out.clear();
        out.resize(across * down * N, 0);
        if across == 0 || down == 0 {
            return;
        }
        let columns = taps(width, across);
        self.scratch.reserve(across * height * 4);
        for (strip, rows) in source.chunks(STRIP * width * N).enumerate() {
            let length = rows.len() / (width * N) * 4;
            self.strip.reserve(width * length);
            let planes = self
                .strip
                .color
                .chunks_exact_mut(length)
                .zip(self.strip.alpha.chunks_exact_mut(length));
            for (x, (color, alpha)) in planes.take(width).enumerate() {
                let lines = color
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(alpha.as_chunks_mut::<4>().0);
                for ((color, alpha), row) in lines.zip(rows.chunks_exact(width * N)) {
                    let [red, green, blue, opacity] = texel::<N>(&row[x * N..][..N]);
                    *color = [red, green, blue, 1.0];
                    *alpha = [opacity; 4];
                }
            }
            for (column, taps) in columns.iter().enumerate() {
                self.strip.gather(&mut self.sums, taps, length);
                for (line, &sum) in self.sums.as_chunks::<4>().0.iter().enumerate() {
                    let at = ((strip * STRIP + line) * across + column) * 4;
                    self.scratch.set(at, settle(sum, taps.inverse).map(unit));
                }
            }
        }
        let length = across * 4;
        for (taps, out) in taps(height, down)
            .iter()
            .zip(out.chunks_exact_mut(across * N))
        {
            self.scratch.gather(&mut self.sums, taps, length);
            for (bytes, &sum) in out
                .as_chunks_mut::<N>()
                .0
                .iter_mut()
                .zip(self.sums.as_chunks::<4>().0)
            {
                bytes.copy_from_slice(&settle(sum, taps.inverse)[4 - N..]);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Bitmaps {
    decoded: Vec<u8>,
    resize: Resize,
}

impl Bitmaps {
    pub(crate) fn render(
        &mut self,
        data: &[u8],
        tables: &Tables,
        glyph: u16,
        size: f32,
    ) -> Option<(Placement, bool, Vec<u8>)> {
        if size == 0.0 {
            return None;
        }
        let strikes = Strikes::read(data, tables)?;
        let strike = strikes.nearest(size as u16, glyph)?;
        let bitmap = strikes.glyph(strike, glyph)?;
        if bitmap.ppem == 0 {
            return None;
        }
        let channels = bitmap.format.channels();
        let scale = size / f32::from(bitmap.ppem);
        let mut pixels = Vec::new();
        let placement = if scale.to_bits() == 1.0f32.to_bits() {
            bitmap.decode(&mut pixels)?;
            Placement {
                left: bitmap.left,
                top: bitmap.top,
                width: bitmap.width as u32,
                height: bitmap.height as u32,
            }
        } else {
            bitmap.decode(&mut self.decoded)?;
            let width = (bitmap.width as f32 * scale) as usize;
            let height = (bitmap.height as f32 * scale) as usize;
            let from = [bitmap.width, bitmap.height];
            if channels == 1 {
                self.resize
                    .run::<1>(&self.decoded, from, [width, height], &mut pixels);
            } else {
                self.resize
                    .run::<4>(&self.decoded, from, [width, height], &mut pixels);
            }
            Placement {
                left: (bitmap.left as f32 * scale) as i32,
                top: (bitmap.top as f32 * scale) as i32,
                width: width as u32,
                height: height as u32,
            }
        };
        Some((placement, channels == 4, pixels))
    }
}
