use super::bits::Bits;
use super::code::Group;
use super::{LENGTHS, LITERALS, subsample};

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
const HASH: u32 = 0x1E35_A7BD;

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

pub(super) fn entropy(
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
