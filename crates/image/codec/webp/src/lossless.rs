use dartel_image::Image;

const ORDER: [usize; 19] = [
    17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
const PLANE: [(i8, i8); 120] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, 2),
    (2, 0),
    (1, 2),
    (-1, 2),
    (2, 1),
    (-2, 1),
    (2, 2),
    (-2, 2),
    (0, 3),
    (3, 0),
    (1, 3),
    (-1, 3),
    (3, 1),
    (-3, 1),
    (2, 3),
    (-2, 3),
    (3, 2),
    (-3, 2),
    (0, 4),
    (4, 0),
    (1, 4),
    (-1, 4),
    (4, 1),
    (-4, 1),
    (3, 3),
    (-3, 3),
    (2, 4),
    (-2, 4),
    (4, 2),
    (-4, 2),
    (0, 5),
    (3, 4),
    (-3, 4),
    (4, 3),
    (-4, 3),
    (5, 0),
    (1, 5),
    (-1, 5),
    (5, 1),
    (-5, 1),
    (2, 5),
    (-2, 5),
    (5, 2),
    (-5, 2),
    (4, 4),
    (-4, 4),
    (3, 5),
    (-3, 5),
    (5, 3),
    (-5, 3),
    (0, 6),
    (6, 0),
    (1, 6),
    (-1, 6),
    (6, 1),
    (-6, 1),
    (2, 6),
    (-2, 6),
    (6, 2),
    (-6, 2),
    (4, 5),
    (-4, 5),
    (5, 4),
    (-5, 4),
    (3, 6),
    (-3, 6),
    (6, 3),
    (-6, 3),
    (0, 7),
    (7, 0),
    (1, 7),
    (-1, 7),
    (5, 5),
    (-5, 5),
    (7, 1),
    (-7, 1),
    (4, 6),
    (-4, 6),
    (6, 4),
    (-6, 4),
    (2, 7),
    (-2, 7),
    (7, 2),
    (-7, 2),
    (3, 7),
    (-3, 7),
    (7, 3),
    (-7, 3),
    (5, 6),
    (-5, 6),
    (6, 5),
    (-6, 5),
    (8, 0),
    (4, 7),
    (-4, 7),
    (7, 4),
    (-7, 4),
    (8, 1),
    (8, 2),
    (6, 6),
    (-6, 6),
    (8, 3),
    (5, 7),
    (-5, 7),
    (7, 5),
    (-7, 5),
    (8, 4),
    (6, 7),
    (-6, 7),
    (7, 6),
    (-7, 6),
    (8, 5),
    (7, 7),
    (-7, 7),
    (8, 6),
    (8, 7),
];
const ROOT: u32 = 11;
const LITERALS: usize = 256;
const LENGTHS: usize = 24;
const DISTANCES: usize = 40;
const HASH: u32 = 0x1E35_A7BD;
const BLACK: u32 = 0xFF00_0000;
const LINK: u32 = 0x8000_0000;

#[derive(Clone, Copy)]
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    hold: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Bits<'a> {
        Bits {
            data,
            at: 0,
            hold: 0,
            count: 0,
        }
    }

    fn fill(&mut self) {
        if let Some(word) = self.data.get(self.at..).and_then(<[u8]>::first_chunk::<8>) {
            self.hold |= u64::from_le_bytes(*word) << self.count;
            self.at += (63 - self.count as usize) >> 3;
            self.count |= 0x38;
        } else {
            self.tail();
        }
    }

    #[cold]
    fn tail(&mut self) {
        while self.count <= 56 {
            self.hold |= u64::from(self.data.get(self.at).copied().unwrap_or(0)) << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    fn skip(&mut self, length: u32) {
        self.hold >>= length;
        self.count -= length;
    }

    fn ensure(&mut self, length: u32) {
        if self.count < length {
            self.fill();
        }
    }

    fn take(&mut self, length: u32) -> usize {
        self.ensure(length);
        let value = self.hold & ((1 << length) - 1);
        self.skip(length);
        value as usize
    }

    fn overrun(&self) -> bool {
        self.at * 8 > self.data.len() * 8 + self.count as usize
    }
}

struct Code {
    table: Box<[u32]>,
    root: u32,
    mask: usize,
}

impl Code {
    fn new(lengths: &[u8]) -> Option<Code> {
        let mut counts = [0_u16; 16];
        let mut longest = 0;
        let mut last = 0;
        for (symbol, &length) in lengths.iter().enumerate() {
            counts[usize::from(length)] += 1;
            if length != 0 {
                longest = longest.max(u32::from(length));
                last = symbol;
            }
        }
        counts[0] = 0;
        match counts
            .iter()
            .map(|&count| usize::from(count))
            .sum::<usize>()
        {
            0 => return None,
            1 => {
                return Some(Code {
                    table: Box::new([last as u32]),
                    root: 0,
                    mask: 0,
                });
            }
            _ => {}
        }
        if counts[1..]
            .iter()
            .fold(1_i32, |open, &count| 2 * open - i32::from(count))
            != 0
        {
            return None;
        }
        let root = longest.min(ROOT);
        let mask = (1 << root) - 1;
        let mut first = [0_u32; 16];
        let mut code = 0;
        for length in 1..16 {
            code = (code + u32::from(counts[length - 1])) << 1;
            first[length] = code;
        }
        let mut extra = vec![0_u32; 1 << root];
        let mut next = first;
        for &length in lengths.iter().filter(|&&length| u32::from(length) > root) {
            let reversed = reverse(next[usize::from(length)], length);
            next[usize::from(length)] += 1;
            let slot = &mut extra[reversed & mask];
            *slot = (*slot).max(u32::from(length) - root);
        }
        let mut table = vec![0_u32; 1 << root];
        let mut offsets = vec![0_u32; 1 << root];
        for (prefix, &bits) in extra.iter().enumerate() {
            if bits > 0 {
                offsets[prefix] = table.len() as u32;
                table[prefix] = LINK | (root + bits) << 16 | table.len() as u32;
                table.resize(table.len() + (1 << bits), 0);
            }
        }
        let mut next = first;
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == 0 {
                continue;
            }
            let reversed = reverse(next[usize::from(length)], length);
            next[usize::from(length)] += 1;
            let length = u32::from(length);
            if length <= root {
                for index in (reversed..1 << root).step_by(1 << length) {
                    table[index] = length << 16 | symbol as u32;
                }
            } else {
                let prefix = reversed & mask;
                let base = offsets[prefix] as usize;
                for index in ((reversed >> root)..1 << extra[prefix]).step_by(1 << (length - root))
                {
                    table[base + index] = (length - root) << 16 | symbol as u32;
                }
            }
        }
        Some(Code {
            table: table.into_boxed_slice(),
            root,
            mask,
        })
    }

    #[inline]
    fn read(&self, bits: &mut Bits<'_>) -> usize {
        let entry = self.table[bits.hold as usize & self.mask];
        if entry < LINK {
            bits.skip(entry >> 16);
            return (entry & 0xFFFF) as usize;
        }
        bits.skip(self.root);
        let entry = self.table[(entry & 0xFFFF) as usize
            + (bits.hold as usize & ((1 << (((entry & !LINK) >> 16) - self.root)) - 1))];
        bits.skip(entry >> 16);
        (entry & 0xFFFF) as usize
    }

    fn only(&self) -> Option<u32> {
        (self.root == 0).then(|| self.table[0])
    }
}

fn reverse(code: u32, length: u8) -> usize {
    usize::from((code as u16).reverse_bits() >> (16 - length))
}

struct Group {
    green: Code,
    red: Code,
    blue: Code,
    alpha: Code,
    distance: Code,
    literal: Option<u32>,
}

enum Transform {
    Predictor(u32, Vec<u32>, usize),
    Color(u32, Vec<u32>, usize),
    Green,
    Index(u32, Vec<u32>, usize),
}

fn code(bits: &mut Bits<'_>, size: usize) -> Option<Code> {
    let mut lengths = vec![0_u8; size];
    if bits.take(1) == 1 {
        let pair = bits.take(1) == 1;
        let width = 1 + 7 * bits.take(1) as u32;
        let first = bits.take(width);
        let second = pair.then(|| bits.take(8));
        for symbol in [Some(first), second].into_iter().flatten() {
            if let Some(length) = lengths.get_mut(symbol) {
                *length = 1;
            }
        }
    } else {
        let mut table = [0_u8; 19];
        for &index in &ORDER[..bits.take(4) + 4] {
            table[index] = bits.take(3) as u8;
        }
        let lengths_code = Code::new(&table)?;
        let mut limit = if bits.take(1) == 1 {
            let width = 2 + 2 * bits.take(3) as u32;
            Some(2 + bits.take(width)).filter(|&limit| limit <= size)?
        } else {
            size
        };
        let mut symbol = 0;
        let mut previous = 8;
        while symbol < size && limit > 0 {
            limit -= 1;
            bits.ensure(15);
            match lengths_code.read(bits) {
                length @ 0..16 => {
                    lengths[symbol] = length as u8;
                    symbol += 1;
                    if length != 0 {
                        previous = length as u8;
                    }
                }
                repeat => {
                    let (extra, base, value) = match repeat {
                        16 => (2, 3, previous),
                        17 => (3, 3, 0),
                        _ => (7, 11, 0),
                    };
                    let end = symbol + base + bits.take(extra);
                    lengths.get_mut(symbol..end)?.fill(value);
                    symbol = end;
                }
            }
        }
    }
    if bits.overrun() {
        return None;
    }
    Code::new(&lengths)
}

fn group(bits: &mut Bits<'_>, cache: usize) -> Option<Group> {
    let green = code(bits, LITERALS + LENGTHS + cache)?;
    let red = code(bits, LITERALS)?;
    let blue = code(bits, LITERALS)?;
    let alpha = code(bits, LITERALS)?;
    Some(Group {
        literal: red
            .only()
            .zip(blue.only())
            .zip(alpha.only())
            .map(|((red, blue), alpha)| alpha << 24 | red << 16 | blue),
        green,
        red,
        blue,
        alpha,
        distance: code(bits, DISTANCES)?,
    })
}

fn subsample(size: usize, shift: u32) -> usize {
    (size + (1 << shift) - 1) >> shift
}

fn distance(symbol: usize, bits: &mut Bits<'_>) -> usize {
    if symbol < 4 {
        return symbol + 1;
    }
    let extra = (symbol - 2) >> 1;
    ((2 + (symbol & 1)) << extra) + bits.take(extra as u32) + 1
}

fn plane(code: usize, width: usize) -> usize {
    match code.checked_sub(1).and_then(|index| PLANE.get(index)) {
        Some(&(across, down)) => (usize::from(down as u8) * width)
            .saturating_add_signed(isize::from(across))
            .max(1),
        None => code - PLANE.len(),
    }
}

fn add(pixel: u32, other: u32) -> u32 {
    ((pixel & 0xFF00_FF00).wrapping_add(other & 0xFF00_FF00) & 0xFF00_FF00)
        | ((pixel & 0x00FF_00FF) + (other & 0x00FF_00FF)) & 0x00FF_00FF
}

fn average(pixel: u32, other: u32) -> u32 {
    (((pixel ^ other) & 0xFEFE_FEFE) >> 1) + (pixel & other)
}

fn channel(pixel: u32, shift: u32) -> i32 {
    ((pixel >> shift) & 0xFF) as i32
}

fn per_channel(combine: impl Fn(u32) -> i32) -> u32 {
    [0, 8, 16, 24].into_iter().fold(0, |pixel, shift| {
        pixel | (combine(shift).clamp(0, 255) as u32) << shift
    })
}

fn select(top: u32, left: u32, corner: u32) -> u32 {
    let distance = |pixel: u32| -> i32 {
        [0, 8, 16, 24]
            .into_iter()
            .map(|shift| (channel(pixel, shift) - channel(corner, shift)).abs())
            .sum()
    };
    if distance(left) <= distance(top) {
        top
    } else {
        left
    }
}

fn full(left: u32, top: u32, corner: u32) -> u32 {
    per_channel(|shift| channel(left, shift) + channel(top, shift) - channel(corner, shift))
}

fn half(left: u32, top: u32, corner: u32) -> u32 {
    let mean = average(left, top);
    per_channel(|shift| channel(mean, shift) + (channel(mean, shift) - channel(corner, shift)) / 2)
}

fn run(
    line: &mut [u32],
    above: &[u32],
    span: std::ops::Range<usize>,
    predict: impl Fn(u32, u32, u32, u32) -> u32,
) {
    let last = line.len() - 1;
    let end = span.end.min(last).max(span.start);
    let (done, rest) = line.split_at_mut(span.start);
    let left = rest[..end - span.start]
        .iter_mut()
        .zip(&above[span.start..end])
        .zip(&above[span.start - 1..])
        .zip(above.get(span.start + 1..).unwrap_or_default())
        .fold(
            done[span.start - 1],
            |left, (((pixel, &top), &corner), &right)| {
                *pixel = add(*pixel, predict(left, top, corner, right));
                *pixel
            },
        );
    if span.contains(&last) {
        line[last] = add(
            line[last],
            predict(left, above[last], above[last - 1], line[0]),
        );
    }
}

fn parallel(
    line: &mut [u32],
    above: &[u32],
    span: std::ops::Range<usize>,
    predict: impl Fn(u32, u32, u32) -> u32,
) {
    let last = line.len() - 1;
    let end = span.end.min(last).max(span.start);
    for (((pixel, &top), &corner), &right) in line[span.start..end]
        .iter_mut()
        .zip(&above[span.start..end])
        .zip(&above[span.start - 1..])
        .zip(above.get(span.start + 1..).unwrap_or_default())
    {
        *pixel = add(*pixel, predict(top, corner, right));
    }
    if span.contains(&last) {
        line[last] = add(line[last], predict(above[last], above[last - 1], line[0]));
    }
}

fn predict(pixels: &mut [u32], width: usize, shift: u32, modes: &[u32]) {
    let tiles = subsample(width, shift);
    pixels[0] = add(pixels[0], BLACK);
    for index in 1..width {
        pixels[index] = add(pixels[index], pixels[index - 1]);
    }
    for row in 1..pixels.len() / width {
        let (done, rest) = pixels.split_at_mut(row * width);
        let above = &done[(row - 1) * width..];
        let line = &mut rest[..width];
        line[0] = add(line[0], above[0]);
        let first = (row >> shift) * tiles;
        for (tile, &mode) in modes[first..first + tiles].iter().enumerate() {
            let span = (tile << shift).max(1)..((tile + 1) << shift).min(width);
            match (mode >> 8) & 15 {
                1 => run(line, above, span, |left, _, _, _| left),
                2 => parallel(line, above, span, |top, _, _| top),
                3 => parallel(line, above, span, |_, _, right| right),
                4 => parallel(line, above, span, |_, corner, _| corner),
                5 => run(line, above, span, |left, top, _, right| {
                    average(average(left, right), top)
                }),
                6 => run(line, above, span, |left, _, corner, _| {
                    average(left, corner)
                }),
                7 => run(line, above, span, |left, top, _, _| average(left, top)),
                8 => parallel(line, above, span, |top, corner, _| average(corner, top)),
                9 => parallel(line, above, span, |top, _, right| average(top, right)),
                10 => run(line, above, span, |left, top, corner, right| {
                    average(average(left, corner), average(top, right))
                }),
                11 => run(line, above, span, |left, top, corner, _| {
                    select(top, left, corner)
                }),
                12 => run(line, above, span, |left, top, corner, _| {
                    full(left, top, corner)
                }),
                13 => run(line, above, span, |left, top, corner, _| {
                    half(left, top, corner)
                }),
                _ => parallel(line, above, span, |_, _, _| BLACK),
            }
        }
    }
}

fn signed(value: u32) -> i16 {
    i16::from(value as u8 as i8)
}

fn decorrelate(pixels: &mut [u32], width: usize, shift: u32, codes: &[u32]) {
    let tiles = subsample(width, shift);
    for (row, line) in pixels.chunks_exact_mut(width).enumerate() {
        let codes = &codes[(row >> shift) * tiles..];
        for (segment, &code) in line.chunks_mut(1 << shift).zip(codes) {
            let [green_red, green_blue, red_blue] = [code, code >> 8, code >> 16].map(signed);
            for pixel in segment {
                let green = signed(*pixel >> 8);
                let red = ((*pixel >> 16) as u8).wrapping_add(((green_red * green) >> 5) as u8);
                let blue = (*pixel as u8)
                    .wrapping_add(((green_blue * green) >> 5) as u8)
                    .wrapping_add(((red_blue * signed(u32::from(red))) >> 5) as u8);
                *pixel = (*pixel & 0xFF00_FF00) | u32::from(red) << 16 | u32::from(blue);
            }
        }
    }
}

fn green(pixels: &mut [u32]) {
    for pixel in pixels {
        let green = (*pixel >> 8) & 0xFF;
        *pixel =
            (*pixel & 0xFF00_FF00) | ((*pixel & 0x00FF_00FF) + (green << 16 | green)) & 0x00FF_00FF;
    }
}

fn expand(packed: &[u32], width: usize, shift: u32, palette: &[u32]) -> Vec<u32> {
    let size = 8 >> shift;
    let mask = (1 << size) - 1;
    packed
        .chunks_exact(subsample(width, shift))
        .flat_map(|line| {
            line.iter()
                .flat_map(|&pixel| {
                    let index = (pixel >> 8) & 0xFF;
                    (0..1 << shift)
                        .map(move |part| palette[(index >> (part * size) & mask) as usize])
                })
                .take(width)
        })
        .collect()
}

fn stream(bits: &mut Bits<'_>, width: usize, height: usize, top: bool) -> Option<Vec<u32>> {
    let mut transforms = Vec::new();
    let mut packed = width;
    if top {
        let mut seen = 0_u8;
        while bits.take(1) == 1 {
            let kind = bits.take(2);
            if seen & 1 << kind != 0 {
                return None;
            }
            seen |= 1 << kind;
            transforms.push(match kind {
                0 | 1 => {
                    let shift = bits.take(3) as u32 + 2;
                    let data = stream(
                        bits,
                        subsample(packed, shift),
                        subsample(height, shift),
                        false,
                    )?;
                    if kind == 0 {
                        Transform::Predictor(shift, data, packed)
                    } else {
                        Transform::Color(shift, data, packed)
                    }
                }
                2 => Transform::Green,
                _ => {
                    let count = bits.take(8) + 1;
                    let shift = match count {
                        1..=2 => 3,
                        3..=4 => 2,
                        5..=16 => 1,
                        _ => 0,
                    };
                    let colors = stream(bits, count, 1, false)?;
                    let mut palette = vec![0_u32; 256];
                    let mut previous = 0;
                    for (slot, &color) in palette.iter_mut().zip(&colors) {
                        previous = add(color, previous);
                        *slot = previous;
                    }
                    let wide = packed;
                    packed = subsample(packed, shift);
                    Transform::Index(shift, palette, wide)
                }
            });
        }
    }
    let cache = if bits.take(1) == 1 {
        Some(bits.take(4) as u32).filter(|shift| (1..=11).contains(shift))?
    } else {
        0
    };
    let (shift, meta) = if top && bits.take(1) == 1 {
        let shift = bits.take(3) as u32 + 2;
        let image = stream(
            bits,
            subsample(packed, shift),
            subsample(height, shift),
            false,
        )?;
        (
            shift,
            image
                .iter()
                .map(|&pixel| ((pixel >> 8) & 0xFFFF) as usize)
                .collect(),
        )
    } else {
        (31, vec![0])
    };
    let mut slots = vec![usize::MAX; meta.iter().max().map_or(1, |&most| most + 1)];
    for &index in &meta {
        slots[index] = 0;
    }
    let mut groups = Vec::new();
    for slot in &mut slots {
        let group = group(bits, if cache == 0 { 0 } else { 1 << cache })?;
        if *slot == 0 {
            *slot = groups.len();
            groups.push(group);
        }
    }
    let meta: Vec<usize> = meta.iter().map(|&index| slots[index]).collect();
    let mut pixels = entropy(bits, packed, height, cache, &groups, shift, &meta)?;
    for transform in transforms.iter().rev() {
        match transform {
            Transform::Predictor(shift, data, wide) => predict(&mut pixels, *wide, *shift, data),
            Transform::Color(shift, data, wide) => decorrelate(&mut pixels, *wide, *shift, data),
            Transform::Green => green(&mut pixels),
            Transform::Index(shift, palette, wide) => {
                pixels = expand(&pixels, *wide, *shift, palette);
            }
        }
    }
    Some(pixels)
}

fn entropy(
    reader: &mut Bits<'_>,
    width: usize,
    height: usize,
    cache: u32,
    groups: &[Group],
    shift: u32,
    meta: &[usize],
) -> Option<Vec<u32>> {
    let total = width * height;
    let tiles = subsample(width, shift);
    let mut pixels = vec![0_u32; total];
    let mut colors = vec![0_u32; if cache == 0 { 0 } else { 1 << cache }];
    let (mut x, mut y, mut at, mut cached) = (0, 0, 0, 0);
    let mut bits = *reader;
    while at < total {
        let group = &groups[meta[(y >> shift) * tiles + (x >> shift)]];
        let start = at;
        let end = at + (((x >> shift) + 1) << shift).min(width) - x;
        while at < end {
            bits.ensure(15);
            let green = group.green.read(&mut bits);
            if green < LITERALS {
                pixels[at] = if let Some(literal) = group.literal {
                    literal | (green << 8) as u32
                } else {
                    bits.ensure(45);
                    let red = group.red.read(&mut bits);
                    let blue = group.blue.read(&mut bits);
                    let alpha = group.alpha.read(&mut bits);
                    (alpha << 24 | red << 16 | green << 8 | blue) as u32
                };
                at += 1;
            } else if green < LITERALS + LENGTHS {
                let length = distance(green - LITERALS, &mut bits);
                bits.ensure(15);
                let symbol = group.distance.read(&mut bits);
                let distance = plane(distance(symbol, &mut bits), width);
                if distance > at || length > total - at {
                    return None;
                }
                if distance == 1 {
                    let value = pixels[at - 1];
                    pixels[at..at + length].fill(value);
                } else if distance >= length {
                    pixels.copy_within(at - distance..at - distance + length, at);
                } else {
                    for index in at..at + length {
                        pixels[index] = pixels[index - distance];
                    }
                }
                at += length;
                break;
            } else {
                while cached < at {
                    let pixel = pixels[cached];
                    colors[(pixel.wrapping_mul(HASH) >> (32 - cache)) as usize] = pixel;
                    cached += 1;
                }
                pixels[at] = colors[green - LITERALS - LENGTHS];
                at += 1;
            }
        }
        x += at - start;
        if x >= width {
            y += x / width;
            x %= width;
        }
    }
    *reader = bits;
    (!bits.overrun()).then_some(pixels)
}

pub(super) fn size(data: &[u8]) -> Option<[u32; 2]> {
    let &[0x2F, b0, b1, b2, b3, ..] = data else {
        return None;
    };
    let bits = u32::from_le_bytes([b0, b1, b2, b3]);
    (bits >> 29 == 0).then_some([(bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1])
}

pub(super) fn argb(data: &[u8], width: usize, height: usize) -> Option<Vec<u32>> {
    let mut bits = Bits::new(data);
    stream(&mut bits, width, height, true).filter(|_| !bits.overrun())
}

pub(super) fn decode(data: &[u8], side: u32) -> Option<Image> {
    let [width, height] = size(data).filter(|sides| sides.iter().all(|&length| length <= side))?;
    let pixels = argb(&data[5..], width as usize, height as usize)?;
    Some(Image {
        width,
        height,
        pixels: pixels
            .iter()
            .flat_map(|&pixel| {
                [
                    (pixel >> 16) as u8,
                    (pixel >> 8) as u8,
                    pixel as u8,
                    (pixel >> 24) as u8,
                ]
            })
            .collect(),
    })
}
