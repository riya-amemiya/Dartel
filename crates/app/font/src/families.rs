use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fontdb::{Database, Family, ID, Query};

use super::{FALLBACKS, Fonts, Library, REGULAR, Typeface};

#[cfg(target_os = "macos")]
const INTERFACE: &[&str] = &["Hiragino Sans", "Helvetica Neue"];
#[cfg(not(target_os = "macos"))]
const INTERFACE: &[&str] = &["Noto Sans CJK JP", "DejaVu Sans", "Liberation Sans"];

fn names(database: &Database) -> Vec<String> {
    database
        .faces()
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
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
            if let Some((name, _)) = face.families.first()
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

    fn named(&self, names: &[&str]) -> Vec<ID> {
        names
            .iter()
            .filter_map(|name| {
                self.database.query(&Query {
                    families: &[Family::Name(name)],
                    ..Query::default()
                })
            })
            .collect()
    }

    fn typefaces(&mut self, ids: &[ID]) -> Vec<Typeface> {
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
                    index: self.database.face(id)?.index,
                })
            })
            .collect()
    }

    pub fn interface(&mut self) -> [Vec<Typeface>; 2] {
        let regular = self.faces[self.styles[REGULAR]].id;
        let fallbacks = self.named(FALLBACKS);
        let proportional: Vec<ID> = self
            .named(INTERFACE)
            .into_iter()
            .chain([regular])
            .chain(fallbacks.iter().copied())
            .collect();
        let monospace: Vec<ID> = [regular].into_iter().chain(fallbacks).collect();
        [self.typefaces(&proportional), self.typefaces(&monospace)]
    }
}
