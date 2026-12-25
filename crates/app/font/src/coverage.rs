use std::mem;

use super::database::Database;
use super::face::Tables;
use super::map;

const PAGES: usize = 0x110;
const PAGE: usize = 0x1000;

#[derive(Clone, Copy, Debug)]
struct Run {
    start: u32,
    ranks: [u32; 2],
}

pub(crate) struct Coverage {
    order: Vec<usize>,
    runs: Vec<Run>,
}

struct Survey {
    order: Vec<usize>,
    pages: Vec<Vec<[u32; 2]>>,
}

impl Survey {
    fn new() -> Survey {
        Survey {
            order: Vec::new(),
            pages: vec![Vec::new(); PAGES],
        }
    }

    fn add(&mut self, id: usize, data: &[u8], index: u32) {
        let Some(tables) = Tables::read(data, index) else {
            return;
        };
        self.order.push(id);
        let rank = self.order.len() as u32;
        let kind = usize::from(tables.colored(data));
        for c in tables.chars(data) {
            let page = &mut self.pages[c as usize / PAGE];
            if page.is_empty() {
                page.resize(PAGE, [0; 2]);
            }
            let slot = &mut page[c as usize % PAGE][kind];
            if *slot == 0 && tables.glyph(data, c) != 0 {
                *slot = rank;
            }
        }
    }

    fn finish(self) -> Coverage {
        let mut runs: Vec<Run> = Vec::new();
        for (first, page) in (0..).step_by(PAGE).zip(&self.pages) {
            let page = if page.is_empty() {
                &[[0; 2]]
            } else {
                &page[..]
            };
            for (start, &ranks) in (first..).zip(page) {
                if runs.last().is_none_or(|run| run.ranks != ranks) {
                    runs.push(Run { start, ranks });
                }
            }
        }
        runs.shrink_to_fit();
        Coverage {
            order: self.order,
            runs,
        }
    }
}

impl Coverage {
    pub(crate) fn read(database: &Database) -> Coverage {
        let faces = database.faces();
        let mut survey = Survey::new();
        let mut seen = vec![false; faces.len()];
        let mut mapped = None;
        for id in database.order() {
            if mem::replace(&mut seen[id], true) {
                continue;
            }
            let face = &faces[id];
            if mapped.as_ref().is_none_or(|&(file, _)| file != face.file) {
                mapped = map(&face.path).map(|data| (face.file, data));
            }
            if let Some((_, data)) = &mapped {
                survey.add(id, data, face.index);
            }
        }
        survey.finish()
    }

    pub(crate) fn faces(&self, c: char) -> impl Iterator<Item = (usize, bool)> + '_ {
        let [text, color] = self
            .runs
            .partition_point(|run| run.start <= u32::from(c))
            .checked_sub(1)
            .map_or([0; 2], |at| self.runs[at].ranks);
        let pair = if color < text {
            [(color, true), (text, false)]
        } else {
            [(text, false), (color, true)]
        };
        pair.into_iter().filter_map(|(rank, colored)| {
            Some((self.order[(rank as usize).checked_sub(1)?], colored))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Coverage, Survey};

    const SYMBOL: (u16, u16) = (3, 0);
    const UNICODE: (u16, u16) = (3, 10);
    const NOTHING: [(usize, bool); 0] = [];

    fn segments(ranges: &[(u16, u16, i16)]) -> Vec<u8> {
        let ranges: Vec<_> = ranges
            .iter()
            .copied()
            .chain([(0xFFFF, 0xFFFF, 1)])
            .collect();
        let doubled = ranges.len() as u16 * 2;
        let mut table: Vec<u8> = [4, 16 + doubled * 4, 0, doubled, 0, 0, 0]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        table.extend(ranges.iter().flat_map(|range| range.1.to_be_bytes()));
        table.extend([0; 2]);
        table.extend(ranges.iter().flat_map(|range| range.0.to_be_bytes()));
        table.extend(ranges.iter().flat_map(|range| range.2.to_be_bytes()));
        table.extend(ranges.iter().flat_map(|_| [0; 2]));
        table
    }

    fn groups(ranges: &[(u32, u32, u32)]) -> Vec<u8> {
        let count = ranges.len() as u32;
        let mut table = vec![0, 12, 0, 0];
        for value in [16 + count * 12, 0, count] {
            table.extend(value.to_be_bytes());
        }
        for &(start, end, glyph) in ranges {
            for value in [start, end, glyph] {
                table.extend(value.to_be_bytes());
            }
        }
        table
    }

    fn font((platform, encoding): (u16, u16), subtable: &[u8], colored: bool) -> Vec<u8> {
        let mut cmap: Vec<u8> = [0, 1, platform, encoding, 0, 12]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        cmap.extend(subtable);
        let tables: Vec<(&[u8; 4], Vec<u8>)> = colored
            .then(|| (b"COLR", vec![0; 4]))
            .into_iter()
            .chain([(b"cmap", cmap)])
            .collect();
        let mut head = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let first = 12 + tables.len() * 16;
        let mut body = Vec::new();
        for (tag, table) in tables {
            head.extend(tag);
            head.extend([0; 4]);
            head.extend(((first + body.len()) as u32).to_be_bytes());
            head.extend((table.len() as u32).to_be_bytes());
            body.extend(table);
        }
        head.extend(body);
        head
    }

    fn survey(fonts: &[(usize, Vec<u8>)]) -> Coverage {
        let mut survey = Survey::new();
        for (id, data) in fonts {
            survey.add(*id, data, 0);
        }
        survey.finish()
    }

    fn holders(coverage: &Coverage, c: char) -> Vec<(usize, bool)> {
        coverage.faces(c).collect()
    }

    #[test]
    fn first_face_with_the_character_is_listed() {
        let coverage = survey(&[
            (7, font(UNICODE, &groups(&[(0x41, 0x43, 1)]), false)),
            (3, font(UNICODE, &groups(&[(0x43, 0x45, 1)]), false)),
        ]);
        assert_eq!(holders(&coverage, 'C'), [(7, false)]);
        assert_eq!(holders(&coverage, 'D'), [(3, false)]);
    }

    #[test]
    fn character_that_no_face_has_lists_nothing() {
        let coverage = survey(&[(0, font(UNICODE, &groups(&[(0x41, 0x43, 1)]), false))]);
        assert_eq!(holders(&coverage, '@'), NOTHING);
        assert_eq!(holders(&coverage, 'D'), NOTHING);
        assert_eq!(holders(&coverage, char::MAX), NOTHING);
    }

    #[test]
    fn text_face_and_color_face_are_listed_in_their_order() {
        let color = font(UNICODE, &groups(&[(0x41, 0x42, 1)]), true);
        let text = font(UNICODE, &groups(&[(0x42, 0x43, 1)]), false);
        let coverage = survey(&[(0, color.clone()), (1, text.clone())]);
        assert_eq!(holders(&coverage, 'B'), [(0, true), (1, false)]);
        let coverage = survey(&[(1, text), (0, color)]);
        assert_eq!(holders(&coverage, 'A'), [(0, true)]);
        assert_eq!(holders(&coverage, 'B'), [(1, false), (0, true)]);
    }

    #[test]
    fn character_that_maps_to_the_missing_glyph_goes_to_the_next_face() {
        let coverage = survey(&[
            (0, font(UNICODE, &groups(&[(0x41, 0x43, 0)]), false)),
            (1, font(UNICODE, &groups(&[(0x41, 0x43, 9)]), false)),
        ]);
        assert_eq!(holders(&coverage, 'A'), [(1, false)]);
        assert_eq!(holders(&coverage, 'B'), [(0, false)]);
    }

    #[test]
    fn segments_of_format_4_are_read() {
        let coverage = survey(&[(
            0,
            font(
                (3, 1),
                &segments(&[(0x41, 0x43, 1), (0x61, 0x61, 1)]),
                false,
            ),
        )]);
        assert_eq!(holders(&coverage, 'A'), [(0, false)]);
        assert_eq!(holders(&coverage, 'D'), NOTHING);
        assert_eq!(holders(&coverage, 'a'), [(0, false)]);
        assert_eq!(holders(&coverage, '\u{FFFF}'), NOTHING);
    }

    #[test]
    fn symbol_face_has_its_characters_at_both_places() {
        let coverage = survey(&[(0, font(SYMBOL, &segments(&[(0xF041, 0xF042, 1)]), false))]);
        assert_eq!(holders(&coverage, 'A'), [(0, false)]);
        assert_eq!(holders(&coverage, '\u{F042}'), [(0, false)]);
        assert_eq!(holders(&coverage, 'C'), NOTHING);
    }

    #[test]
    fn range_over_two_pages_is_one_run() {
        let coverage = survey(&[(0, font(UNICODE, &groups(&[(0xFFE, 0x1001, 1)]), false))]);
        assert_eq!(holders(&coverage, '\u{FFE}'), [(0, false)]);
        assert_eq!(holders(&coverage, '\u{1001}'), [(0, false)]);
        assert_eq!(holders(&coverage, '\u{1002}'), NOTHING);
        assert_eq!(coverage.runs.len(), 3);
    }

    #[test]
    fn group_past_the_last_character_ends_there() {
        let coverage = survey(&[(
            0,
            font(UNICODE, &groups(&[(0x10_FFFF, u32::MAX, 1)]), false),
        )]);
        assert_eq!(holders(&coverage, char::MAX), [(0, false)]);
    }
}
