use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::database::Database;
use super::{FALLBACKS, Fonts, Library, REGULAR, Typeface};

#[cfg(target_os = "macos")]
const INTERFACE: &[&str] = &["Hiragino Sans", "Helvetica Neue"];
#[cfg(not(target_os = "macos"))]
const INTERFACE: &[&str] = &["Noto Sans CJK JP", "DejaVu Sans", "Liberation Sans"];

fn names(database: &Database) -> Vec<String> {
    database
        .faces()
        .iter()
        .flat_map(|face| face.families.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

impl Library {
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        names(&self.0)
    }
}

impl Fonts {
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        names(&self.database)
    }

    #[must_use]
    pub fn families(&self) -> Vec<(String, bool)> {
        let mut families = BTreeMap::new();
        for face in self.database.faces() {
            if let Some(name) = face.families.first()
                && !name.starts_with('.')
            {
                families
                    .entry(name.clone())
                    .and_modify(|monospaced| *monospaced |= face.monospaced)
                    .or_insert(face.monospaced);
            }
        }
        families.into_iter().collect()
    }

    fn named(&self, names: &[&str]) -> Vec<usize> {
        names
            .iter()
            .filter_map(|name| self.database.family(name))
            .collect()
    }

    fn typefaces(&mut self, ids: &[usize]) -> Vec<Typeface> {
        let mut seen = Vec::new();
        ids.iter()
            .filter_map(|&id| {
                if seen.contains(&id) {
                    return None;
                }
                seen.push(id);
                let slot = self.load(id)?;
                Some(Typeface {
                    data: Arc::clone(&self.faces[slot].data),
                    index: self.database.faces().get(id)?.index,
                })
            })
            .collect()
    }

    pub fn interface(&mut self) -> [Vec<Typeface>; 2] {
        let regular = self.faces[self.styles[REGULAR]].id;
        let fallbacks = self.named(FALLBACKS);
        let proportional: Vec<usize> = self
            .named(INTERFACE)
            .into_iter()
            .chain([regular])
            .chain(fallbacks.iter().copied())
            .collect();
        let monospace: Vec<usize> = [regular].into_iter().chain(fallbacks).collect();
        [self.typefaces(&proportional), self.typefaces(&monospace)]
    }
}
