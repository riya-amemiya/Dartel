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
        Some((index, self.faces[index].glyph(c)))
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
        self.load(id)
    }

    pub(super) fn colorful(&mut self, c: char) -> Option<usize> {
        if let Some(&cached) = self.emoji.get(&c) {
            return cached;
        }
        let holder = self.holders(c).find(|&(_, colored)| colored);
        let found = holder.and_then(|(id, _)| self.load(id));
        self.emoji.insert(c, found);
        found
    }

    pub(super) fn drawing(&self, c: char, style: usize) -> Option<usize> {
        [self.styles[style], self.styles[REGULAR]]
            .into_iter()
            .find(|&index| self.faces[index].glyph(c) != 0)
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
