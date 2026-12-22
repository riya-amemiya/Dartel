use super::face::{Tables, Tag};
use super::{Library, gsub, map, regular, sfnt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feature {
    pub tag: [u8; 4],
    pub name: Option<String>,
    pub standard: bool,
}

fn read(data: &[u8], index: u32) -> Option<Vec<Feature>> {
    let tables = Tables::read(data, index)?;
    let gsub = tables.offset(Tag::Gsub);
    let names = tables.table(data, Tag::Name);
    let records = if gsub == 0 {
        None
    } else {
        gsub::records(data, gsub)
    }?;
    Some(
        records
            .into_iter()
            .map(|record| Feature {
                tag: record.tag,
                name: record.label.and_then(|id| sfnt::label(names?, id)),
                standard: record.standard,
            })
            .collect(),
    )
}

impl Library {
    #[must_use]
    pub fn features(&self, family: &str) -> Vec<Feature> {
        regular(&self.0, family)
            .and_then(|id| {
                let face = &self.0.faces()[id];
                read(&map(&face.path)?, face.index)
            })
            .unwrap_or_default()
    }
}
