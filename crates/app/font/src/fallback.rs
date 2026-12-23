use super::face::Tables;
use super::{Fonts, REGULAR, map};

fn textual(c: char) -> bool {
    dartel_width::width(c) != Some(2)
}

impl Fonts {
    pub(super) fn resolve(&mut self, c: char, style: usize) -> Option<(usize, u16)> {
        for index in [self.styles[style], self.styles[REGULAR]] {
            let glyph = self.faces[index].glyph(c);
            if glyph != 0 {
                return Some((index, self.vary(index, glyph)));
            }
        }
        let index = if let Some(&cached) = self.fallbacks.get(&c) {
            cached
        } else {
            let found = self.discover(c);
            self.fallbacks.insert(c, found);
            found
        }?;
        Some(self.styled(index, c, style))
    }

    fn styled(&mut self, index: usize, c: char, style: usize) -> (usize, u16) {
        if style != REGULAR {
            let styled = self.sibling(index, style);
            let glyph = self.faces[styled].glyph(c);
            if glyph != 0 {
                return (styled, glyph);
            }
        }
        (index, self.faces[index].glyph(c))
    }

    fn sibling(&mut self, index: usize, style: usize) -> usize {
        if let Some(cached) = self.faces[index].styled[style] {
            return cached;
        }
        let found = self
            .database
            .styled(self.faces[index].id, style)
            .and_then(|id| self.load(id, style))
            .unwrap_or(index);
        self.faces[index].styled[style] = Some(found);
        found
    }

    fn covers(&self, id: usize, c: char) -> Option<bool> {
        let face = self.database.faces().get(id)?;
        let check = |data: &[u8]| {
            Tables::read(data, face.index)
                .filter(|tables| tables.glyph(data, c) != 0)
                .map(|tables| tables.colored(data))
        };
        match self.shared(face.file) {
            Some(data) => check((**data).as_ref()),
            None => check(&map(&face.path)?),
        }
    }

    fn holders(&self, c: char) -> impl Iterator<Item = (usize, bool)> + '_ {
        let coverage = self.database.coverage();
        let scanned = coverage.is_none().then(|| self.database.order());
        self.preferred
            .iter()
            .copied()
            .chain(scanned.into_iter().flatten())
            .filter_map(move |id| Some((id, self.covers(id, c)?)))
            .chain(
                coverage
                    .into_iter()
                    .flat_map(move |coverage| coverage.faces(c)),
            )
    }

    #[cold]
    fn discover(&mut self, c: char) -> Option<usize> {
        let text = textual(c);
        let mut backup = None;
        let found = self.holders(c).find(|&(id, colored)| {
            let skipped = text && colored;
            if skipped {
                backup.get_or_insert(id);
            }
            !skipped
        });
        let id = found.map(|(id, _)| id).or(backup)?;
        self.load(id, REGULAR)
    }

    pub(super) fn colorful(&mut self, c: char) -> Option<usize> {
        if let Some(&cached) = self.emoji.get(&c) {
            return cached;
        }
        let holder = self.holders(c).find(|&(_, colored)| colored);
        let found = holder.and_then(|(id, _)| self.load(id, REGULAR));
        self.emoji.insert(c, found);
        found
    }

    pub(super) fn drawing(&mut self, c: char, style: usize) -> Option<usize> {
        [self.styles[style], self.styles[REGULAR]]
            .into_iter()
            .find(|&index| self.faces[index].glyph(c) != 0)
            .or_else(|| {
                let index = self.fallbacks.get(&c).copied().flatten()?;
                Some(self.styled(index, c, style).0)
            })
    }
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::{env, fs, process};

    use super::super::database::{Database, Info, Style};
    use super::super::{Fonts, Library, Setup};
    use super::textual;

    const LATIN: RangeInclusive<char> = 'A'..='z';
    const HIRAGANA: RangeInclusive<char> = '\u{3041}'..='\u{3096}';

    type Font = (&'static str, [u16; 2], Style, Vec<u8>);

    fn cmap(range: RangeInclusive<char>) -> Vec<u8> {
        let mut bytes = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        bytes.extend(b"cmap");
        for value in [0, 28, 40, 1, 0x0003_000A, 12, 0x000C_0000, 28, 0, 1] {
            bytes.extend(u32::to_be_bytes(value));
        }
        for value in [u32::from(*range.start()), u32::from(*range.end()), 1] {
            bytes.extend(value.to_be_bytes());
        }
        bytes
    }

    fn latin() -> Font {
        ("Latin", [400; 2], Style::Normal, cmap(LATIN))
    }

    fn kana(weight: u16, style: Style) -> Font {
        ("Kana", [weight; 2], style, cmap(HIRAGANA))
    }

    fn with<T>(name: &str, fonts: Vec<Font>, run: impl FnOnce(&mut Fonts) -> T) -> T {
        let dir: PathBuf =
            env::temp_dir().join(format!("dartel-fallback-{}-{name}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        let faces = fonts
            .into_iter()
            .enumerate()
            .map(|(file, (family, weights, style, bytes))| {
                let path = dir.join(format!("{file}.ttf"));
                fs::write(&path, bytes).unwrap();
                Info {
                    path,
                    file,
                    index: 0,
                    families: vec![String::from(family)],
                    style,
                    weights,
                    stretch: 5,
                    monospaced: false,
                }
            })
            .collect();
        let setup = Setup {
            family: "Latin",
            fallback: &[],
            features: &[],
            ligatures: false,
        };
        let library = Library(Arc::new(Database::new(faces, String::new())));
        let result = run(&mut Fonts::new(library, setup, 12.0, [0; 2]).unwrap());
        fs::remove_dir_all(&dir).ok();
        result
    }

    fn drawn(fonts: &mut Fonts, c: char) -> [Option<usize>; 4] {
        [0, 1, 2, 3].map(|style| {
            let (index, _) = fonts.resolve(c, style)?;
            Some(fonts.faces[index].id)
        })
    }

    #[test]
    fn bold_and_italic_come_from_the_family_of_the_fallback_face() {
        let fonts = vec![
            latin(),
            kana(400, Style::Normal),
            kana(700, Style::Italic),
            kana(400, Style::Italic),
            kana(700, Style::Normal),
        ];
        let found = with("family", fonts, |fonts| drawn(fonts, '\u{3042}'));
        assert_eq!(found, [Some(1), Some(4), Some(3), Some(2)]);
    }

    #[test]
    fn next_character_of_a_fallback_face_takes_the_same_styled_faces() {
        let fonts = vec![latin(), kana(400, Style::Normal), kana(700, Style::Normal)];
        let [first, second] = with("next", fonts, |fonts| {
            ['\u{3042}', '\u{3044}'].map(|c| drawn(fonts, c))
        });
        assert_eq!(first, second);
    }

    #[test]
    fn bold_italic_without_an_italic_face_is_bold() {
        let fonts = vec![latin(), kana(400, Style::Normal), kana(700, Style::Normal)];
        let found = with("upright", fonts, |fonts| drawn(fonts, '\u{3042}'));
        assert_eq!(found, [Some(1), Some(2), Some(1), Some(2)]);
    }

    #[test]
    fn family_of_one_face_draws_every_style_with_it() {
        let fonts = vec![latin(), kana(400, Style::Normal)];
        let found = with("single", fonts, |fonts| drawn(fonts, '\u{3042}'));
        assert_eq!(found, [Some(1); 4]);
    }

    #[test]
    fn variable_fallback_font_is_drawn_at_the_weight_of_each_style() {
        let fonts = vec![latin(), ("Kana", [100, 900], Style::Normal, cmap(HIRAGANA))];
        let found = with("variable", fonts, |fonts| {
            [0, 1, 2, 3].map(|style| {
                let (index, _) = fonts.resolve('\u{3042}', style).unwrap();
                (fonts.faces[index].id, fonts.faces[index].weight)
            })
        });
        assert_eq!(found, [(1, 400), (1, 700), (1, 400), (1, 700)]);
    }

    #[test]
    fn variable_font_family_is_loaded_once_per_weight() {
        let fonts = vec![("Latin", [200, 600], Style::Normal, cmap(LATIN))];
        let (styles, weights) = with("weights", fonts, |fonts| {
            let weights: Vec<u16> = fonts.faces.iter().map(|face| face.weight).collect();
            (fonts.styles, weights)
        });
        assert_eq!(styles, [0, 1, 0, 1]);
        assert_eq!(weights, [400, 600]);
    }

    #[test]
    fn bold_face_without_the_character_leaves_it_to_the_regular_one() {
        let fonts = vec![
            latin(),
            kana(400, Style::Normal),
            ("Kana", [700; 2], Style::Normal, cmap(LATIN)),
        ];
        let found = with("missing", fonts, |fonts| drawn(fonts, '\u{3042}'));
        assert_eq!(found, [Some(1); 4]);
    }

    #[test]
    fn bold_face_that_cannot_be_read_leaves_the_character_to_the_regular_one() {
        let fonts = vec![
            latin(),
            kana(400, Style::Normal),
            ("Kana", [700; 2], Style::Normal, b"wOFF".to_vec()),
        ];
        let found = with("broken", fonts, |fonts| drawn(fonts, '\u{3042}'));
        assert_eq!(found, [Some(1); 4]);
    }

    #[test]
    fn character_that_no_face_has_is_not_drawn() {
        let fonts = vec![latin(), kana(400, Style::Normal)];
        let found = with("none", fonts, |fonts| drawn(fonts, '\u{4E2D}'));
        assert_eq!(found, [None; 4]);
    }

    #[test]
    fn sequence_uses_the_face_that_draws_its_first_character() {
        let fonts = vec![latin(), kana(400, Style::Normal), kana(700, Style::Normal)];
        let [resolved, drawing] = with("sequence", fonts, |fonts| {
            let (resolved, _) = fonts.resolve('\u{3042}', 1).unwrap();
            [Some(resolved), fonts.drawing('\u{3042}', 1)]
        });
        assert_eq!(resolved, drawing);
    }

    #[test]
    fn symbol_with_a_text_default_is_textual() {
        assert!(textual('\u{23FA}'));
        assert!(textual('\u{26A0}'));
    }

    #[test]
    fn emoji_with_an_emoji_default_is_not_textual() {
        assert!(!textual('\u{1F600}'));
        assert!(!textual('\u{2705}'));
    }

    #[test]
    fn wide_ideograph_is_not_textual() {
        assert!(!textual('\u{4E2D}'));
    }
}
