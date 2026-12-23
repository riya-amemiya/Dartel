use std::ops::RangeInclusive;

use super::be;
use super::fixed;
use super::variation::support;

pub(crate) const PHANTOMS: usize = 4;
const SHARED: u16 = 0x8000;
const COUNT: u16 = 0x0FFF;
const EMBEDDED: u16 = 0x8000;
const INTERMEDIATE: u16 = 0x4000;
const PRIVATE: u16 = 0x2000;

pub(crate) struct Gvar<'a> {
    table: &'a [u8],
    coordinates: &'a [i16],
}

fn numbers(data: &[u8], at: &mut usize) -> Option<Vec<usize>> {
    let first = usize::from(be::u8(data, *at)?);
    *at += 1;
    let count = if first & 0x80 == 0 {
        first
    } else {
        *at += 1;
        (first & 0x7F) << 8 | usize::from(be::u8(data, *at - 1)?)
    };
    let mut numbers = Vec::with_capacity(count);
    let mut number = 0;
    while numbers.len() < count {
        let control = be::u8(data, *at)?;
        *at += 1;
        for _ in 0..=control & 0x7F {
            number += if control & 0x80 == 0 {
                *at += 1;
                usize::from(be::u8(data, *at - 1)?)
            } else {
                *at += 2;
                usize::from(be::u16(data, *at - 2)?)
            };
            numbers.push(number);
        }
    }
    Some(numbers)
}

fn unpack(data: &[u8], at: &mut usize, count: usize) -> Option<Vec<i32>> {
    let mut values = Vec::with_capacity(count);
    while values.len() < count {
        let control = be::u8(data, *at)?;
        *at += 1;
        for _ in 0..=control & 0x3F {
            let start = *at;
            let (value, size) = match control >> 6 {
                0 => (i32::from(be::u8(data, start)?.cast_signed()), 1),
                1 => (i32::from(be::i16(data, start)?), 2),
                2 => (0, 0),
                _ => (be::i32(data, start)?, 4),
            };
            *at += size;
            values.push(value);
        }
    }
    Some(values)
}

fn between(value: i32, places: [i32; 2], deltas: [i32; 2]) -> i32 {
    let ([low, high], [first, last]) = if places[0] <= places[1] {
        (places, deltas)
    } else {
        ([places[1], places[0]], [deltas[1], deltas[0]])
    };
    if low == high {
        return if first == last { first } else { 0 };
    }
    if value <= low {
        first
    } else if value >= high {
        last
    } else {
        let [value, low, high, first, last] = [value, low, high, first, last].map(i64::from);
        (first + (last - first) * (value - low) / (high - low)) as i32
    }
}

fn interpolate(
    points: &[[i32; 2]],
    contour: RangeInclusive<usize>,
    touched: &[bool],
    deltas: &mut [[i32; 2]],
) {
    let (start, end) = contour.clone().into_inner();
    let anchors: Vec<usize> = contour.filter(|&index| touched[index]).collect();
    let following = anchors.iter().cycle().skip(1);
    for (&before, &after) in anchors.iter().zip(following) {
        let mut index = before;
        loop {
            index = if index == end { start } else { index + 1 };
            if index == after {
                break;
            }
            deltas[index] = [0, 1].map(|axis| {
                between(
                    points[index][axis],
                    [points[before][axis], points[after][axis]],
                    [deltas[before][axis], deltas[after][axis]],
                )
            });
        }
    }
}

impl<'a> Gvar<'a> {
    pub(crate) fn new(table: &'a [u8], coordinates: &'a [i16]) -> Gvar<'a> {
        Gvar { table, coordinates }
    }

    fn glyph(&self, glyph: u16) -> Option<&'a [u8]> {
        if glyph >= be::u16(self.table, 12)? {
            return None;
        }
        let long = be::u16(self.table, 14)? & 1 != 0;
        let base = be::u32(self.table, 16)? as usize;
        let offset = |index: usize| {
            let offset = if long {
                be::u32(self.table, 20 + index * 4)? as usize
            } else {
                usize::from(be::u16(self.table, 20 + index * 2)?) * 2
            };
            base.checked_add(offset)
        };
        let index = usize::from(glyph);
        self.table.get(offset(index)?..offset(index + 1)?)
    }

    fn scalar(&self, peaks: &[u8], bounds: Option<(&[u8], &[u8])>) -> i32 {
        let coordinates = self.coordinates.iter().copied();
        (0..)
            .step_by(2)
            .zip(coordinates)
            .fold(fixed::ONE, |scalar, (at, coordinate)| {
                let read = |bytes| be::i16(bytes, at).unwrap_or(0);
                let peak = read(peaks);
                let [start, end] = bounds.map_or([peak.min(0), peak.max(0)], |(starts, ends)| {
                    [read(starts), read(ends)]
                });
                support(scalar, coordinate, [start, peak, end])
            })
    }

    pub(crate) fn deltas(
        &self,
        glyph: u16,
        points: &[[i32; 2]],
        ends: &[usize],
        count: usize,
    ) -> Option<Vec<[i32; 2]>> {
        let data = self.glyph(glyph)?;
        let axes = usize::from(be::u16(self.table, 4)?) * 2;
        let peaks = be::u32(self.table, 8)? as usize;
        let tuples = be::u16(data, 0)?;
        let mut body = usize::from(be::u16(data, 2)?);
        let shared = if tuples & SHARED == 0 {
            Vec::new()
        } else {
            numbers(data, &mut body)?
        };
        let mut header = 4;
        let mut sums = vec![[0i32; 2]; count];
        for _ in 0..tuples & COUNT {
            let size = usize::from(be::u16(data, header)?);
            let flags = be::u16(data, header + 2)?;
            header += 4;
            let mut take = |len: usize| {
                header += len;
                data.get(header - len..header)
            };
            let peak = if flags & EMBEDDED == 0 {
                let at = peaks + usize::from(flags & COUNT) * axes;
                self.table.get(at..at + axes)?
            } else {
                take(axes)?
            };
            let bounds = if flags & INTERMEDIATE == 0 {
                None
            } else {
                Some((take(axes)?, take(axes)?))
            };
            let mut at = body;
            body += size;
            let scalar = self.scalar(peak, bounds);
            if scalar == 0 {
                continue;
            }
            let own = if flags & PRIVATE == 0 {
                None
            } else {
                Some(numbers(data, &mut at)?)
            };
            let numbers = own.as_ref().unwrap_or(&shared);
            let given = if numbers.is_empty() {
                count
            } else {
                numbers.len()
            };
            let values = unpack(data, &mut at, given * 2)?;
            let given = (0..given).map(|index| {
                [values[index], values[index + given]].map(|value| value.wrapping_mul(scalar))
            });
            let mut moves = vec![[0; 2]; count];
            if numbers.is_empty() {
                moves
                    .iter_mut()
                    .zip(given)
                    .for_each(|(slot, delta)| *slot = delta);
            } else {
                let mut touched = vec![false; count];
                for (&number, delta) in numbers.iter().zip(given) {
                    if let Some(slot) = moves.get_mut(number) {
                        *slot = delta;
                        touched[number] = true;
                    }
                }
                let mut start = 0;
                for &end in ends {
                    interpolate(points, start..=end, &touched, &mut moves);
                    start = end + 1;
                }
            }
            for (sum, delta) in sums.iter_mut().zip(moves) {
                *sum = [0, 1].map(|axis| sum[axis].wrapping_add(delta[axis]));
            }
        }
        Some(sums)
    }
}

#[cfg(test)]
mod tests {
    use super::{Gvar, between, interpolate, numbers, unpack};
    use crate::fixed::ONE;

    const SQUARE: [[i32; 2]; 4] = [[0, 0], [100, 0], [100, 100], [0, 100]];

    fn table(glyph: &[u8]) -> Vec<u8> {
        let mut table: Vec<u8> = [1, 0, 1, 1, 0, 28, 1, 0, 0, 30, 0, glyph.len() as u16 / 2]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        table.extend([0; 4]);
        table.extend([0x40, 0]);
        table.extend(glyph);
        table
    }

    #[test]
    fn point_numbers_add_up_over_runs_of_bytes_and_words() {
        let mut at = 0;
        let data = [4, 1, 3, 2, 0x81, 1, 0, 0, 1];
        assert_eq!(numbers(&data, &mut at), Some(vec![3, 5, 261, 262]));
        assert_eq!(at, data.len());
    }

    #[test]
    fn point_count_of_more_than_seven_bits_takes_two_bytes() {
        let mut at = 0;
        let mut data = vec![0x80, 130, 0x7F];
        data.extend([1; 128]);
        data.extend([1, 1, 1]);
        assert_eq!(numbers(&data, &mut at), Some((1..=130).collect()));
        assert_eq!(numbers(&data[..9], &mut 0), None);
    }

    #[test]
    fn deltas_unpack_from_zeros_bytes_words_and_longs() {
        let mut at = 0;
        let data = [0x81, 1, 5, 0xFB, 0x40, 1, 0, 0xC0, 0, 1, 0, 0];
        assert_eq!(
            unpack(&data, &mut at, 6),
            Some(vec![0, 0, 5, -5, 256, 65536])
        );
        assert_eq!(at, data.len());
        assert_eq!(unpack(&data, &mut 0, 7), None);
    }

    #[test]
    fn point_between_two_moved_ones_takes_its_share_of_their_deltas() {
        assert_eq!(between(25, [0, 100], [0, 40]), 10);
        assert_eq!(between(25, [100, 0], [40, 0]), 10);
    }

    #[test]
    fn point_past_two_moved_ones_takes_the_delta_of_the_nearer() {
        assert_eq!(between(-5, [0, 100], [8, 40]), 8);
        assert_eq!(between(120, [0, 100], [8, 40]), 40);
    }

    #[test]
    fn point_beside_two_at_one_place_moves_only_when_they_agree() {
        assert_eq!(between(5, [50, 50], [8, 8]), 8);
        assert_eq!(between(5, [50, 50], [8, 9]), 0);
    }

    #[test]
    fn interpolation_wraps_around_the_end_of_a_contour() {
        let mut deltas = [[0, 0], [20, 4], [0, 0], [10, 8]];
        interpolate(&SQUARE, 0..=3, &[false, true, false, true], &mut deltas);
        assert_eq!(deltas, [[10, 4], [20, 4], [20, 8], [10, 8]]);
    }

    #[test]
    fn contour_with_one_moved_point_moves_as_a_whole() {
        let mut deltas = [[0, 0], [20, 4], [0, 0], [0, 0]];
        interpolate(&SQUARE, 0..=3, &[false, true, false, false], &mut deltas);
        assert_eq!(deltas, [[20, 4]; 4]);
    }

    #[test]
    fn contour_without_a_moved_point_stays() {
        let mut deltas = [[0, 0]; 4];
        interpolate(&SQUARE, 0..=3, &[false; 4], &mut deltas);
        assert_eq!(deltas, [[0, 0]; 4]);
    }

    #[test]
    fn deltas_of_named_points_carry_the_points_between_them() {
        let glyph = [0x80, 1, 0, 8, 0, 5, 0, 0, 3, 2, 0, 1, 4, 2, 10, 20, 6, 0x82];
        let table = table(&glyph);
        let deltas = Gvar::new(&table, &[0x2000]).deltas(0, &SQUARE, &[3], 8);
        let [near, far, rest] = [[5, 0], [10, 0], [0, 0]].map(|delta| delta.map(|x| x * ONE));
        assert_eq!(
            deltas,
            Some(vec![near, far, far, near, rest, [3 * ONE, 0], rest, rest])
        );
    }

    #[test]
    fn deltas_without_point_numbers_cover_every_point() {
        let glyph = [0, 1, 0, 8, 0, 8, 0x20, 0, 0, 4, 1, 2, 3, 4, 5, 0x84];
        let table = table(&glyph);
        let deltas = Gvar::new(&table, &[0x4000]).deltas(0, &[[0, 0]], &[0], 5);
        assert_eq!(
            deltas,
            Some((1..=5).map(|x| [x * ONE, 0]).collect::<Vec<_>>())
        );
    }

    #[test]
    fn region_of_its_own_ends_a_tuple_past_its_last_coordinate() {
        let glyph = [
            0, 1, 0, 14, 0, 4, 0xE0, 0, 0x20, 0, 0, 0, 0x30, 0, 0, 0, 9, 0x80,
        ];
        let table = table(&glyph);
        let first = |coordinate| {
            Gvar::new(&table, &[coordinate])
                .deltas(0, &[[0, 0]], &[0], 1)
                .map(|deltas| deltas[0])
        };
        assert_eq!(first(0x2000), Some([9 * ONE, 0]));
        assert_eq!(first(0x3000), Some([0, 0]));
    }

    #[test]
    fn glyph_outside_the_table_has_no_deltas() {
        let table = table(&[]);
        assert_eq!(Gvar::new(&table, &[0x4000]).deltas(0, &[], &[], 4), None);
        assert_eq!(Gvar::new(&table, &[0x4000]).deltas(1, &[], &[], 4), None);
    }
}
