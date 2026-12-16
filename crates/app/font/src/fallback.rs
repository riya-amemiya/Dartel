use std::ops::ControlFlow;

use swash::{FontRef, Tag, tag_from_bytes};

use super::{FALLBACKS, Fonts, REGULAR, map};

const COLORS: [Tag; 3] = [
    tag_from_bytes(b"COLR"),
    tag_from_bytes(b"sbix"),
    tag_from_bytes(b"CBDT"),
];

fn colored(font: FontRef<'_>) -> bool {
    COLORS.iter().any(|&tag| font.table(tag).is_some())
}

fn textual(c: char) -> bool {
    dartel_width::width(c) != Some(2)
}

impl Fonts {
    pub(super) fn resolve(&mut self, c: char, style: usize) -> Option<(usize, u16)> {
        for index in [self.styles[style], self.styles[REGULAR]] {
            let glyph = self.faces[index].font().charmap().map(c);
            if glyph != 0 {
                return Some((index, glyph));
            }
        }
        let index = if let Some(&cached) = self.fallbacks.get(&c) {
            cached
        } else {
            let found = self.discover(c);
            self.fallbacks.insert(c, found);
            found
        }?;
        Some((index, self.faces[index].font().charmap().map(c)))
    }

    fn candidates(&self) -> impl Iterator<Item = usize> + '_ {
        let faces = self.database.faces();
        self.preferred
            .iter()
            .copied()
            .chain(
                FALLBACKS
                    .iter()
                    .filter_map(|name| self.database.family(name)),
            )
            .chain(
                faces
                    .iter()
                    .enumerate()
                    .filter(|(_, face)| face.monospaced)
                    .map(|(id, _)| id),
            )
            .chain(0..faces.len())
    }

    fn covers(&self, id: usize, c: char) -> Option<bool> {
        let face = self.database.faces().get(id)?;
        let check = |data: &[u8]| {
            FontRef::from_index(data, face.index as usize)
                .filter(|font| font.charmap().map(c) != 0)
                .map(colored)
        };
        match self.shared(face.file) {
            Some(data) => check((**data).as_ref()),
            None => check(&map(&face.path)?),
        }
    }

    #[cold]
    fn discover(&mut self, c: char) -> Option<usize> {
        let text = textual(c);
        let id = match self
            .candidates()
            .try_fold(None, |backup, id| match self.covers(id, c) {
                Some(true) if text => ControlFlow::Continue(backup.or(Some(id))),
                Some(_) => ControlFlow::Break(id),
                None => ControlFlow::Continue(backup),
            }) {
            ControlFlow::Break(id) => id,
            ControlFlow::Continue(backup) => backup?,
        };
        self.load(id)
    }

    pub(super) fn colorful(&mut self, c: char) -> Option<usize> {
        if let Some(&cached) = self.emoji.get(&c) {
            return cached;
        }
        let id = self
            .candidates()
            .find(|&id| self.covers(id, c) == Some(true));
        let found = id.and_then(|id| self.load(id));
        self.emoji.insert(c, found);
        found
    }

    pub(super) fn drawing(&self, c: char, style: usize) -> Option<usize> {
        [self.styles[style], self.styles[REGULAR]]
            .into_iter()
            .find(|&index| self.faces[index].font().charmap().map(c) != 0)
            .or_else(|| self.fallbacks.get(&c).copied().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::textual;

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
