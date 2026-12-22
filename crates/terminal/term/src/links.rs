use std::collections::HashMap;
use std::sync::Arc;

const MAX_LINKS: usize = u16::MAX as usize;
const MAX_KEPT: usize = MAX_LINKS / 4 * 3;

#[derive(Clone, Debug, Default)]
pub(super) struct Links {
    uris: Vec<Option<Arc<str>>>,
    ids: HashMap<Arc<str>, u16>,
    free: Vec<u16>,
}

impl Links {
    pub(super) fn get(&self, id: u16) -> Option<&str> {
        self.uris
            .get(usize::from(id).checked_sub(1)?)
            .and_then(Option::as_deref)
    }

    pub(super) fn id(&self, uri: &str) -> Option<u16> {
        self.ids.get(uri).copied()
    }

    pub(super) fn is_full(&self) -> bool {
        self.free.is_empty() && self.uris.len() == MAX_LINKS
    }

    pub(super) fn insert(&mut self, uri: &str) -> u16 {
        let link: Arc<str> = Arc::from(uri);
        let id = if let Some(id) = self.free.pop() {
            self.uris[usize::from(id) - 1] = Some(Arc::clone(&link));
            id
        } else {
            self.uris.push(Some(Arc::clone(&link)));
            self.uris.len() as u16
        };
        self.ids.insert(link, id);
        id
    }

    pub(super) fn retain(&mut self, kept: &Kept) {
        for (id, slot) in (1..=u16::MAX).zip(&mut self.uris) {
            if !kept.contains(id)
                && let Some(link) = slot.take()
            {
                self.ids.remove(&link);
                self.free.push(id);
            }
        }
    }
}

pub(super) struct Kept {
    ids: Vec<bool>,
    count: usize,
}

impl Kept {
    pub(super) fn new() -> Kept {
        Kept {
            ids: vec![false; MAX_LINKS + 1],
            count: 0,
        }
    }

    pub(super) fn is_full(&self) -> bool {
        self.count == MAX_KEPT
    }

    #[inline]
    pub(super) fn contains(&self, id: u16) -> bool {
        id == 0 || self.ids[usize::from(id)]
    }

    #[inline]
    pub(super) fn keep(&mut self, id: u16) {
        if !self.contains(id) && !self.is_full() {
            self.ids[usize::from(id)] = true;
            self.count += 1;
        }
    }
}
