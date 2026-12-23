use std::cmp::Ordering;

use super::be;
use super::fixed;

const WEIGHT: [u8; 4] = *b"wght";
const LEAST: i32 = 1 << 16;
const MOST: i32 = 1000 << 16;
const LONG: u16 = 0x8000;
const WORDS: u16 = 0x7FFF;

#[derive(Clone, Copy)]
struct Axis {
    tag: [u8; 4],
    least: i32,
    default: i32,
    most: i32,
}

impl Axis {
    fn normalize(self, value: i32) -> i32 {
        let value = value.max(self.least).min(self.most);
        match value.cmp(&self.default) {
            Ordering::Less => -fixed::div(self.default - value, self.default - self.least),
            Ordering::Equal => 0,
            Ordering::Greater => fixed::div(value - self.default, self.most - self.default),
        }
    }
}

fn axes(fvar: &[u8]) -> Option<Vec<Axis>> {
    let start = usize::from(be::u16(fvar, 4)?);
    let count = usize::from(be::u16(fvar, 8)?);
    let size = usize::from(be::u16(fvar, 10)?);
    (0..count)
        .map(|index| {
            let axis = fvar.get(start + index * size..)?;
            Some(Axis {
                tag: *axis.first_chunk()?,
                least: be::i32(axis, 4)?,
                default: be::i32(axis, 8)?,
                most: be::i32(axis, 12)?,
            })
        })
        .collect()
}

fn weight(axes: &[Axis]) -> Option<Axis> {
    axes.iter().copied().find(|axis| {
        axis.tag == WEIGHT
            && LEAST <= axis.least
            && axis.least <= axis.default
            && axis.default <= axis.most
            && axis.most <= MOST
    })
}

pub(crate) fn weights(fvar: &[u8]) -> Option<[u16; 2]> {
    let axis = weight(&axes(fvar)?)?;
    Some([axis.least, axis.most].map(|value| ((value + 0x8000) >> 16) as u16))
}

fn round(coordinate: i32) -> i16 {
    ((coordinate + 2) >> 2) as i16
}

fn segment(map: &[[u8; 4]], coordinate: i32) -> i32 {
    let pair = |&[a, b, c, d]: &[u8; 4]| {
        [[a, b], [c, d]].map(|half| i32::from(i16::from_be_bytes(half)) * 4)
    };
    let mut last: Option<[i32; 2]> = None;
    for [from, to] in map.iter().map(pair) {
        if coordinate <= from {
            return match last {
                Some([before, base]) if coordinate < from => {
                    base + fixed::mul_div(coordinate - before, to - base, from - before)
                }
                _ => to,
            };
        }
        last = Some([from, to]);
    }
    last.map_or(coordinate, |[_, to]| to)
}

fn bend(avar: &[u8], coordinates: &mut [i32]) -> Option<()> {
    let count = usize::from(be::u16(avar, 6)?);
    let mut at = 8;
    for index in 0..count {
        let len = usize::from(be::u16(avar, at)?) * 4;
        let map = avar.get(at + 2..at + 2 + len)?;
        if let Some(coordinate) = coordinates.get_mut(index) {
            *coordinate = segment(map.as_chunks().0, *coordinate);
        }
        at += 2 + len;
    }
    if be::u16(avar, 0)? < 2 {
        return Some(());
    }
    let map = match be::u32(avar, at)? {
        0 => None,
        offset => Some(avar.get(offset as usize..)?),
    };
    let bent: Vec<i16> = coordinates.iter().copied().map(round).collect();
    let store = Store {
        data: avar.get(be::u32(avar, at + 4)? as usize..)?,
        coordinates: &bent,
    };
    for (index, coordinate) in (0..).zip(coordinates) {
        let delta = place(map, index).and_then(|place| store.delta(place));
        *coordinate = (*coordinate + (delta.unwrap_or(0) >> 14)).clamp(-fixed::ONE, fixed::ONE);
    }
    Some(())
}

pub(crate) fn coordinates(fvar: &[u8], avar: Option<&[u8]>, wanted: u16) -> Option<Box<[i16]>> {
    let axes = axes(fvar)?;
    weight(&axes)?;
    let mut coordinates: Vec<i32> = axes
        .iter()
        .map(|axis| {
            if axis.tag == WEIGHT {
                axis.normalize(i32::from(wanted) << 16)
            } else {
                0
            }
        })
        .collect();
    if let Some(avar) = avar {
        bend(avar, &mut coordinates);
    }
    let coordinates: Box<[i16]> = coordinates.into_iter().map(round).collect();
    coordinates
        .iter()
        .any(|&coordinate| coordinate != 0)
        .then_some(coordinates)
}

pub(crate) fn support(scalar: i32, coordinate: i16, [start, peak, end]: [i16; 3]) -> i32 {
    if peak == 0 || coordinate == peak || start > peak || peak > end || (start < 0 && end > 0) {
        return scalar;
    }
    if coordinate <= start || coordinate >= end {
        return 0;
    }
    let distance = |from: i16, to: i16| i32::from(to) - i32::from(from);
    if coordinate < peak {
        fixed::mul_div(scalar, distance(start, coordinate), distance(start, peak))
    } else {
        fixed::mul_div(scalar, distance(coordinate, end), distance(peak, end))
    }
}

type Place = (u16, u16);

fn place(map: Option<&[u8]>, index: u32) -> Option<Place> {
    let Some(map) = map else {
        return Some((0, u16::try_from(index).ok()?));
    };
    let (count, start) = if be::u8(map, 0)? == 0 {
        (u32::from(be::u16(map, 2)?), 4)
    } else {
        (be::u32(map, 2)?, 6)
    };
    let format = be::u8(map, 1)?;
    let size = usize::from(format >> 4 & 3) + 1;
    let at = start + index.min(count.checked_sub(1)?) as usize * size;
    let entry = map
        .get(at..at + size)?
        .iter()
        .fold(0, |entry, &byte| entry << 8 | u32::from(byte));
    let bits = u32::from(format & 15) + 1;
    Some(((entry >> bits) as u16, (entry & ((1 << bits) - 1)) as u16))
}

#[derive(Clone, Copy)]
pub(crate) struct Store<'a> {
    data: &'a [u8],
    coordinates: &'a [i16],
}

impl<'a> Store<'a> {
    pub(crate) fn new(data: &'a [u8], coordinates: &'a [i16]) -> Store<'a> {
        Store { data, coordinates }
    }

    fn subtable(&self, index: u16) -> Option<&'a [u8]> {
        if index >= be::u16(self.data, 6)? {
            return None;
        }
        self.data
            .get(be::u32(self.data, 8 + usize::from(index) * 4)? as usize..)
    }

    fn scalar(&self, region: u16) -> Option<i32> {
        let regions = self.data.get(be::u32(self.data, 2)? as usize..)?;
        let axes = usize::from(be::u16(regions, 0)?);
        if region >= be::u16(regions, 2)? {
            return None;
        }
        let at = 4 + usize::from(region) * axes * 6;
        let mut scalar = fixed::ONE;
        for (axis, span) in regions
            .get(at..at + axes * 6)?
            .as_chunks::<6>()
            .0
            .iter()
            .enumerate()
        {
            let &[a, b, c, d, e, f] = span;
            scalar = support(
                scalar,
                self.coordinates.get(axis).copied().unwrap_or(0),
                [[a, b], [c, d], [e, f]].map(i16::from_be_bytes),
            );
        }
        Some(scalar)
    }

    pub(crate) fn scalars(&self, index: u16) -> Option<Vec<i32>> {
        let subtable = self.subtable(index)?;
        (0..usize::from(be::u16(subtable, 4)?))
            .map(|region| self.scalar(be::u16(subtable, 6 + region * 2)?))
            .collect()
    }

    fn delta(&self, (outer, inner): Place) -> Option<i32> {
        let subtable = self.subtable(outer)?;
        if inner >= be::u16(subtable, 0)? {
            return None;
        }
        let format = be::u16(subtable, 2)?;
        let words = usize::from(format & WORDS);
        let scalars = self.scalars(outer)?;
        let long = format & LONG != 0;
        let unit = if long { 2 } else { 1 };
        let row = (scalars.len() + words) * unit;
        let start = 6 + scalars.len() * 2 + usize::from(inner) * row;
        let row = subtable.get(start..start + row)?;
        let mut sum = 0i32;
        for (index, scalar) in scalars.into_iter().enumerate() {
            let at = (index + index.min(words)) * unit;
            let delta = match (index < words, long) {
                (true, true) => be::i32(row, at)?,
                (false, false) => i32::from(be::u8(row, at)?.cast_signed()),
                _ => i32::from(be::i16(row, at)?),
            };
            sum = sum.wrapping_add(delta.wrapping_mul(scalar));
        }
        Some(sum)
    }
}

fn float(value: i32) -> f32 {
    value as f32 * (1.0 / 65536.0)
}

pub(crate) fn advance(hvar: &[u8], coordinates: &[i16], glyph: u16) -> Option<f32> {
    let store = Store::new(hvar.get(be::u32(hvar, 4)? as usize..)?, coordinates);
    let map = match be::u32(hvar, 8)? {
        0 => None,
        offset => Some(hvar.get(offset as usize..)?),
    };
    store.delta(place(map, u32::from(glyph))?).map(float)
}

pub(crate) fn metric(mvar: &[u8], coordinates: &[i16], tag: [u8; 4]) -> Option<f32> {
    let size = usize::from(be::u16(mvar, 6)?);
    let store = Store::new(mvar.get(usize::from(be::u16(mvar, 10)?)..)?, coordinates);
    (0..usize::from(be::u16(mvar, 8)?))
        .filter_map(|index| mvar.get(12 + index * size..))
        .find(|record| record.starts_with(&tag))
        .and_then(|record| store.delta((be::u16(record, 4)?, be::u16(record, 6)?)))
        .map(float)
}

#[cfg(test)]
mod tests {
    use super::{Store, advance, coordinates, metric, place, support, weights};
    use crate::fixed::ONE;

    fn words(values: &[u16]) -> Vec<u8> {
        values.iter().copied().flat_map(u16::to_be_bytes).collect()
    }

    fn signed(values: &[i16]) -> Vec<u8> {
        values.iter().copied().flat_map(i16::to_be_bytes).collect()
    }

    fn fvar(axes: &[([u8; 4], [f32; 3])]) -> Vec<u8> {
        let mut table = words(&[1, 0, 16, 2, axes.len() as u16, 20, 0, 4]);
        for (tag, range) in axes {
            table.extend(tag);
            for value in range {
                table.extend(((value * 65536.0) as i32).to_be_bytes());
            }
            table.extend([0; 4]);
        }
        table
    }

    fn avar(maps: &[&[[i16; 2]]]) -> Vec<u8> {
        let mut table = words(&[1, 0, 0, maps.len() as u16]);
        for map in maps {
            table.extend((map.len() as u16).to_be_bytes());
            table.extend(signed(map.as_flattened()));
        }
        table
    }

    fn store(regions: &[[i16; 3]], format: u16, rows: &[&[u8]]) -> Vec<u8> {
        let count = regions.len() as u16;
        let mut table = words(&[1, 0, 12, 1, 0, 16 + count * 6]);
        table.extend(words(&[1, count]));
        table.extend(signed(regions.as_flattened()));
        table.extend(words(&[rows.len() as u16, format, count]));
        table.extend((0..count).flat_map(u16::to_be_bytes));
        table.extend(rows.concat());
        table
    }

    fn at(weight: u16) -> Option<Box<[i16]>> {
        coordinates(&fvar(&[(*b"wght", [200.0, 400.0, 700.0])]), None, weight)
    }

    #[test]
    fn weight_axis_gives_the_range_of_weights() {
        let axes = [
            (*b"wdth", [75.0, 100.0, 100.0]),
            (*b"wght", [200.0, 400.0, 700.0]),
        ];
        assert_eq!(weights(&fvar(&axes)), Some([200, 700]));
        assert_eq!(weights(&fvar(&axes[..1])), None);
    }

    #[test]
    fn weight_axis_outside_the_specification_is_left_alone() {
        let table = fvar(&[(*b"wght", [0.48, 1.0, 3.2])]);
        assert_eq!(weights(&table), None);
        assert_eq!(coordinates(&table, None, 700), None);
    }

    #[test]
    fn weight_becomes_its_share_of_the_distance_from_the_default() {
        assert_eq!(at(200).as_deref(), Some(&[-0x4000][..]));
        assert_eq!(at(300).as_deref(), Some(&[-0x2000][..]));
        assert_eq!(at(550).as_deref(), Some(&[0x2000][..]));
        assert_eq!(at(700).as_deref(), Some(&[0x4000][..]));
    }

    #[test]
    fn weight_past_an_end_of_the_axis_stops_there() {
        assert_eq!(at(100), at(200));
        assert_eq!(at(900), at(700));
    }

    #[test]
    fn default_weight_gives_no_coordinates() {
        assert_eq!(at(400), None);
    }

    #[test]
    fn other_axes_stay_at_their_default() {
        let table = fvar(&[
            (*b"wdth", [75.0, 100.0, 125.0]),
            (*b"wght", [100.0, 400.0, 700.0]),
        ]);
        assert_eq!(
            coordinates(&table, None, 700).as_deref(),
            Some(&[0, 0x4000][..])
        );
    }

    #[test]
    fn avar_bends_a_coordinate_between_two_points_of_its_map() {
        let map = avar(&[&[
            [-0x4000, -0x4000],
            [0, 0],
            [0x2000, 0x1000],
            [0x4000, 0x4000],
        ]]);
        let table = fvar(&[(*b"wght", [100.0, 400.0, 800.0])]);
        let bent = |weight| coordinates(&table, Some(&map), weight);
        assert_eq!(bent(500).as_deref(), Some(&[0x800][..]));
        assert_eq!(bent(600).as_deref(), Some(&[0x1000][..]));
        assert_eq!(bent(700).as_deref(), Some(&[0x2800][..]));
        assert_eq!(bent(250).as_deref(), Some(&[-0x2000][..]));
    }

    #[test]
    fn second_version_of_avar_adds_the_deltas_of_its_store() {
        let mut map = avar(&[&[]]);
        map[1] = 2;
        map.extend([0u32, 18].into_iter().flat_map(u32::to_be_bytes));
        map.extend(store(&[[0, 0x4000, 0x4000]], 1, &[&signed(&[-0x1000])]));
        assert_eq!(
            coordinates(&fvar(&[(*b"wght", [100.0, 400.0, 800.0])]), Some(&map), 600).as_deref(),
            Some(&[0x1800][..])
        );
    }

    #[test]
    fn support_rises_to_the_peak_and_falls_after_it() {
        let span = [0, 0x2000, 0x4000];
        let scalar = |coordinate| support(ONE, coordinate, span);
        assert_eq!(scalar(0), 0);
        assert_eq!(scalar(0x1000), ONE / 2);
        assert_eq!(scalar(0x2000), ONE);
        assert_eq!(scalar(0x3000), ONE / 2);
        assert_eq!(scalar(0x4000), 0);
        assert_eq!(scalar(-0x1000), 0);
    }

    #[test]
    fn support_of_an_axis_without_a_peak_changes_nothing() {
        assert_eq!(support(ONE / 2, 0x1000, [0; 3]), ONE / 2);
        assert_eq!(support(ONE, 0x1000, [-0x4000, 0x4000, 0x4000]), ONE);
    }

    #[test]
    fn index_map_splits_an_entry_and_repeats_its_last_one() {
        let map = [0, 0x11, 0, 2, 0, 0b0_0110, 0, 0b1_1101];
        assert_eq!(place(Some(&map), 0), Some((1, 2)));
        assert_eq!(place(Some(&map), 1), Some((7, 1)));
        assert_eq!(place(Some(&map), 9), Some((7, 1)));
        assert_eq!(place(Some(&[1, 0, 0, 0, 0, 1, 3]), 0), Some((1, 1)));
        assert_eq!(place(None, 9), Some((0, 9)));
    }

    #[test]
    fn delta_reads_the_wide_and_the_narrow_columns_of_a_row() {
        let regions = [[0, 0x4000, 0x4000], [0, 0x2000, 0x4000]];
        let short = store(&regions, 1, &[&[0, 1, 1], &[1, 44, 0xF6]]);
        let long = store(&regions, 0x8001, &[&[0, 0, 0, 4, 0xFF, 0xFE]]);
        let coordinates = [0x3000];
        let delta = |data, inner| Store::new(data, &coordinates).delta((0, inner));
        assert_eq!(delta(&short, 0), Some(ONE * 3 / 4 + ONE / 2));
        assert_eq!(delta(&short, 1), Some(300 * ONE * 3 / 4 - 10 * ONE / 2));
        assert_eq!(delta(&short, 2), None);
        assert_eq!(delta(&long, 0), Some(2 * ONE));
    }

    #[test]
    fn hvar_gives_the_change_of_an_advance_width() {
        let regions = [[0, 0x4000, 0x4000]];
        let mut table = words(&[1, 0, 0, 20, 0, 0, 0, 0, 0, 0]);
        table.extend(store(&regions, 0, &[&[10], &[40]]));
        assert_eq!(advance(&table, &[0x2000], 1), Some(20.0));
        let map = table.len() as u16;
        table[10..12].copy_from_slice(&map.to_be_bytes());
        table.extend([0, 0, 0, 2, 1, 0]);
        assert_eq!(advance(&table, &[0x2000], 1), Some(5.0));
    }

    #[test]
    fn mvar_gives_the_change_of_a_named_metric() {
        let mut table = words(&[1, 0, 0, 8, 2, 28]);
        table.extend(b"stro\0\0\0\0unds\0\0\0\x01");
        table.extend(store(&[[0, 0x4000, 0x4000]], 0, &[&[8], &[50]]));
        assert_eq!(metric(&table, &[0x4000], *b"unds"), Some(50.0));
        assert_eq!(metric(&table, &[0x2000], *b"stro"), Some(4.0));
        assert_eq!(metric(&table, &[0x4000], *b"hasc"), None);
    }
}
