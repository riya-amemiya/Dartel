use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

use hc_internal::encoding::{DecodeOptions, MACINTOSH, decode_all};

use super::database::{Info, Style};
use super::variation;

const TYPOGRAPHIC_FAMILY: u16 = 16;
const FAMILY: u16 = 1;
const POSTSCRIPT: u16 = 6;

fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&pair| u16::from_be_bytes(pair))
}

fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..)?
        .first_chunk()
        .map(|&quad| u32::from_be_bytes(quad))
}

struct Source {
    file: File,
    len: u64,
}

impl Source {
    fn read(&self, offset: u64, len: usize) -> Option<Vec<u8>> {
        if offset.checked_add(len as u64)? > self.len {
            return None;
        }
        let mut bytes = vec![0; len];
        self.file.read_exact_at(&mut bytes, offset).ok()?;
        Some(bytes)
    }

    fn starts(&self) -> Option<Vec<(u32, u64)>> {
        if self.read(0, 4)? != b"ttcf" {
            return Some(vec![(0, 0)]);
        }
        let count = be32(&self.read(8, 4)?, 0)?;
        let offsets = self.read(12, count as usize * 4)?;
        let first = 12 + u64::from(count) * 4;
        Some(
            (0..count)
                .zip(offsets.as_chunks::<4>().0)
                .map(|(index, &offset)| (index, u64::from(u32::from_be_bytes(offset))))
                .filter(|&(_, offset)| offset >= first)
                .collect(),
        )
    }

    fn face(&self, path: &Path, file: usize, index: u32, start: u64) -> Option<Info> {
        let header = self.read(start, 12)?;
        if !matches!(&header[..4], [0, 1, 0, 0] | b"true" | b"OTTO") {
            return None;
        }
        let count = usize::from(be16(&header, 4)?);
        let records = self.read(start + 12, count * 16)?;
        let records = records.as_chunks::<16>().0;
        let table = |tag: &[u8; 4], most: usize| {
            let at = records
                .binary_search_by(|record| record[..4].cmp(tag))
                .ok()?;
            let offset = u64::from(be32(&records[at], 8)?);
            let len = be32(&records[at], 12)? as usize;
            if offset.checked_add(len as u64)? > self.len {
                return None;
            }
            Some((self.read(offset, len.min(most))?, len))
        };
        let families = families(&table(b"name", usize::MAX)?.0)?;
        let (mut style, weight, stretch) = table(b"OS/2", 64)
            .and_then(|(head, len)| os2(&head, len))
            .unwrap_or((Style::Normal, 400, 5));
        let (monospaced, italic) = table(b"post", 16).map_or((false, false), |(head, _)| {
            let set = |range| {
                head.get(range)
                    .is_none_or(|bytes: &[u8]| bytes.iter().any(|&byte| byte != 0))
            };
            (set(12..16), set(4..8))
        });
        let weights = table(b"fvar", usize::MAX)
            .and_then(|(fvar, _)| variation::weights(&fvar))
            .unwrap_or([weight; 2]);
        if style == Style::Normal && italic {
            style = Style::Italic;
        }
        Some(Info {
            path: path.to_path_buf(),
            file,
            index,
            families,
            style,
            weights,
            stretch,
            monospaced,
        })
    }
}

pub(crate) fn faces(path: &Path, file: usize) -> Vec<Info> {
    let Some(source) = File::open(path).ok().and_then(|file| {
        Some(Source {
            len: file.metadata().ok()?.len(),
            file,
        })
    }) else {
        return Vec::new();
    };
    source
        .starts()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(index, start)| source.face(path, file, index, start))
        .collect()
}

fn os2(head: &[u8], len: usize) -> Option<(Style, u16, u16)> {
    let version = be16(head, 0)?;
    let least = match version {
        0 => 78,
        1 => 86,
        2..=4 => 96,
        5 => 100,
        _ => return None,
    };
    if len < least {
        return None;
    }
    let selection = be16(head, 62)?;
    let style = if selection & 1 != 0 {
        Style::Italic
    } else if version >= 4 && selection & 0x200 != 0 {
        Style::Oblique
    } else {
        Style::Normal
    };
    let stretch = be16(head, 6)?;
    Some((
        style,
        be16(head, 4)?,
        if (1..=9).contains(&stretch) {
            stretch
        } else {
            5
        },
    ))
}

#[derive(Clone, Copy)]
struct Name<'a> {
    platform: u16,
    encoding: u16,
    language: u16,
    id: u16,
    text: &'a [u8],
}

impl Name<'_> {
    fn unicode(self) -> bool {
        self.platform == 0 || (self.platform == 3 && self.encoding <= 1)
    }

    fn roman(self) -> bool {
        self.platform == 1 && self.encoding == 0
    }

    fn english(self) -> bool {
        (self.platform == 3 && self.language == 0x0409) || (self.roman() && self.language == 0)
    }

    fn decode(self) -> Option<String> {
        if self.unicode() {
            char::decode_utf16(
                self.text
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_be_bytes(pair)),
            )
            .collect::<Result<_, _>>()
            .ok()
        } else if self.roman() {
            let options = DecodeOptions {
                encoding: Some(MACINTOSH),
                bom_sniffing: false,
            };
            String::from_utf8(decode_all(self.text, &options).into_owned()).ok()
        } else {
            None
        }
    }
}

fn names(table: &[u8]) -> Option<impl Iterator<Item = Name<'_>> + Clone> {
    let count = usize::from(be16(table, 2)?);
    let storage = usize::from(be16(table, 4)?);
    let start = match be16(table, 0)? {
        0 => 6,
        1 => 8 + usize::from(be16(table, 6)?.checked_mul(4)?),
        _ => return None,
    };
    let end = start + count * 12;
    let records = table.get(start..end)?;
    let storage = table.get(end.max(storage)..)?;
    Some(records.as_chunks::<12>().0.iter().map_while(move |record| {
        let platform = be16(record, 0)?;
        if platform > 4 {
            return None;
        }
        let offset = usize::from(be16(record, 10)?);
        Some(Name {
            platform,
            encoding: be16(record, 2)?,
            language: be16(record, 4)?,
            id: be16(record, 6)?,
            text: storage.get(offset..offset + usize::from(be16(record, 8)?))?,
        })
    }))
}

fn families(table: &[u8]) -> Option<Vec<String>> {
    let names = names(table)?;
    let collect = |id: u16| {
        let mut found: Vec<(String, bool)> = names
            .clone()
            .filter(|name| name.id == id && name.unicode())
            .filter_map(|name| Some((name.decode()?, name.english())))
            .collect();
        if !found.iter().any(|&(_, english)| english) {
            found.extend(
                names
                    .clone()
                    .filter(|name| name.id == id && name.roman())
                    .find_map(|name| Some((name.decode()?, name.english()))),
            );
        }
        found
    };
    let mut found = collect(TYPOGRAPHIC_FAMILY);
    if found.is_empty() {
        found = collect(FAMILY);
    }
    if found.len() > 1
        && let Some(at) = found.iter().position(|&(_, english)| english)
    {
        found.swap(0, at);
    }
    names
        .clone()
        .find(|name| name.id == POSTSCRIPT && (name.unicode() || name.roman()))?
        .decode()?;
    (!found.is_empty()).then(|| found.into_iter().map(|(name, _)| name).collect())
}

pub(crate) fn family(table: &[u8]) -> Option<String> {
    let names = names(table)?;
    names
        .clone()
        .find(|name| name.id == FAMILY && name.platform == 0)
        .or_else(|| names.clone().find(|name| name.id == FAMILY))?
        .decode()
}

pub(crate) fn label(table: &[u8], id: u16) -> Option<String> {
    let names = names(table)?.filter(|name| name.id == id && (name.unicode() || name.roman()));
    names
        .clone()
        .find(|name| name.english())
        .or_else(|| names.clone().next())?
        .decode()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::{env, fs, process};

    use super::{Info, Style, faces, label};

    const WINDOWS: (u16, u16) = (3, 1);
    const MAC: (u16, u16) = (1, 0);

    struct Name {
        platform: (u16, u16),
        language: u16,
        id: u16,
        text: Vec<u8>,
    }

    fn windows(language: u16, id: u16, text: &str) -> Name {
        Name {
            platform: WINDOWS,
            language,
            id,
            text: text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        }
    }

    fn name_table(names: &[Name]) -> Vec<u8> {
        let storage = 6 + names.len() * 12;
        let mut table: Vec<u8> = [0, names.len() as u16, storage as u16]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        let mut text: Vec<u8> = Vec::new();
        for name in names {
            for value in [
                name.platform.0,
                name.platform.1,
                name.language,
                name.id,
                name.text.len() as u16,
                text.len() as u16,
            ] {
                table.extend(value.to_be_bytes());
            }
            text.extend(&name.text);
        }
        table.extend(text);
        table
    }

    fn os2(version: u16, weight: u16, width: u16, selection: u16) -> Vec<u8> {
        let mut table = vec![0; 96];
        table[..2].copy_from_slice(&version.to_be_bytes());
        table[4..6].copy_from_slice(&weight.to_be_bytes());
        table[6..8].copy_from_slice(&width.to_be_bytes());
        table[62..64].copy_from_slice(&selection.to_be_bytes());
        table
    }

    fn post(angle: u32, fixed: u32) -> Vec<u8> {
        let mut table = vec![0; 32];
        table[4..8].copy_from_slice(&angle.to_be_bytes());
        table[12..16].copy_from_slice(&fixed.to_be_bytes());
        table
    }

    fn directory(tables: &[(&[u8; 4], Vec<u8>)], start: usize) -> (Vec<u8>, Vec<u8>) {
        let mut sorted: Vec<_> = tables.iter().collect();
        sorted.sort_by_key(|(tag, _)| **tag);
        let mut head = vec![0, 1, 0, 0];
        head.extend((sorted.len() as u16).to_be_bytes());
        head.extend([0; 6]);
        let mut body = Vec::new();
        let first = start + 12 + sorted.len() * 16;
        for (tag, table) in sorted {
            head.extend(*tag);
            head.extend([0; 4]);
            head.extend(((first + body.len()) as u32).to_be_bytes());
            head.extend((table.len() as u32).to_be_bytes());
            body.extend(table);
        }
        (head, body)
    }

    fn font(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let (mut head, body) = directory(tables, 0);
        head.extend(body);
        head
    }

    fn read(name: &str, bytes: &[u8]) -> Vec<Info> {
        let path: PathBuf =
            env::temp_dir().join(format!("dartel-sfnt-{}-{name}.ttf", process::id()));
        fs::write(&path, bytes).unwrap();
        let found = faces(&path, 0);
        fs::remove_file(&path).ok();
        found
    }

    fn named(family: &str) -> Vec<u8> {
        name_table(&[windows(0x0409, 1, family), windows(0x0409, 6, "PostScript")])
    }

    #[test]
    fn typographic_family_wins_and_english_moves_first() {
        let table = name_table(&[
            windows(0x0409, 1, "Family"),
            windows(0x0411, 16, "Japanese"),
            windows(0x0409, 16, "English"),
            windows(0x0409, 6, "PostScript"),
        ]);
        let found = read("typographic", &font(&[(b"name", table)]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].families, ["English", "Japanese"]);
    }

    #[test]
    fn mac_roman_name_is_read_without_an_english_unicode_one() {
        let table = name_table(&[
            windows(0x0411, 1, "Japanese"),
            Name {
                platform: MAC,
                language: 0,
                id: 1,
                text: b"Caf\x8E".to_vec(),
            },
            windows(0x0409, 6, "PostScript"),
        ]);
        let found = read("roman", &font(&[(b"name", table)]));
        assert_eq!(found[0].families, ["Caf\u{E9}", "Japanese"]);
    }

    #[test]
    fn label_of_a_feature_is_english_when_the_font_has_it() {
        let table = name_table(&[
            windows(0x0411, 256, "Japanese"),
            windows(0x0409, 256, "Classic construction"),
            windows(0x0411, 257, "Only"),
        ]);
        assert_eq!(label(&table, 256).as_deref(), Some("Classic construction"));
        assert_eq!(label(&table, 257).as_deref(), Some("Only"));
        assert_eq!(label(&table, 258), None);
    }

    #[test]
    fn face_without_a_postscript_name_is_left_out() {
        let table = name_table(&[windows(0x0409, 1, "Family")]);
        assert!(read("postscript", &font(&[(b"name", table)])).is_empty());
    }

    #[test]
    fn os2_and_post_give_weight_width_style_and_pitch() {
        let found = read(
            "os2",
            &font(&[
                (b"name", named("Mono")),
                (b"OS/2", os2(4, 700, 3, 0x200)),
                (b"post", post(0xFFF4_0000, 1)),
            ]),
        );
        let face = &found[0];
        assert_eq!(
            (face.weights, face.stretch, face.style, face.monospaced),
            ([700; 2], 3, Style::Oblique, true)
        );
    }

    #[test]
    fn italic_angle_makes_an_upright_face_italic() {
        let found = read(
            "angle",
            &font(&[
                (b"name", named("Slanted")),
                (b"OS/2", os2(3, 400, 5, 0x200)),
                (b"post", post(0xFFF4_0000, 0)),
            ]),
        );
        assert_eq!(
            (found[0].style, found[0].monospaced),
            (Style::Italic, false)
        );
    }

    #[test]
    fn missing_os2_and_post_give_the_defaults() {
        let face = &read("defaults", &font(&[(b"name", named("Plain"))]))[0];
        assert_eq!(
            (face.weights, face.stretch, face.style, face.monospaced),
            ([400; 2], 5, Style::Normal, false)
        );
    }

    fn fvar(tag: [u8; 4], range: [u16; 3]) -> Vec<u8> {
        let mut table: Vec<u8> = [1, 0, 16, 2, 1, 20, 0, 4]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        table.extend(tag);
        for value in range {
            table.extend((u32::from(value) << 16).to_be_bytes());
        }
        table.extend([0; 4]);
        table
    }

    #[test]
    fn variable_face_has_the_range_of_its_weight_axis() {
        let face = &read(
            "variable",
            &font(&[
                (b"name", named("Variable")),
                (b"OS/2", os2(4, 200, 5, 0)),
                (b"fvar", fvar(*b"wght", [200, 200, 900])),
            ]),
        )[0];
        assert_eq!(face.weights, [200, 900]);
    }

    #[test]
    fn variable_face_without_a_weight_axis_has_the_weight_of_os2() {
        let face = &read(
            "width",
            &font(&[
                (b"name", named("Variable")),
                (b"OS/2", os2(4, 300, 5, 0)),
                (b"fvar", fvar(*b"wdth", [75, 100, 125])),
            ]),
        )[0];
        assert_eq!(face.weights, [300; 2]);
    }

    #[test]
    fn collection_lists_each_face_with_its_index() {
        let start = 12 + 2 * 4;
        let (first_head, first_body) = directory(&[(b"name", named("One"))], start);
        let second = start + first_head.len() + first_body.len();
        let (second_head, second_body) = directory(&[(b"name", named("Two"))], second);
        let mut bytes = b"ttcf".to_vec();
        for value in [0x0001_0000, 2, start as u32, second as u32] {
            bytes.extend(u32::to_be_bytes(value));
        }
        for part in [first_head, first_body, second_head, second_body] {
            bytes.extend(part);
        }
        let found = read("collection", &bytes);
        let listed: Vec<_> = found
            .iter()
            .map(|face| (face.index, face.families[0].as_str()))
            .collect();
        assert_eq!(listed, [(0, "One"), (1, "Two")]);
    }

    #[test]
    fn unknown_magic_gives_no_face() {
        let mut bytes = font(&[(b"name", named("Family"))]);
        bytes[..4].copy_from_slice(b"wOFF");
        assert!(read("magic", &bytes).is_empty());
    }
}
