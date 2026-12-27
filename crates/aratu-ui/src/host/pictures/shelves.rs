//! The decoded images that nothing shows now, by how long they have waited to be shown again. The
//! last ones stay in the memory of the app, and those before them are lent to the system, which
//! takes them once it is short of memory.

use std::collections::BTreeMap;

use super::decoded::ImageKey;

pub(super) const MOST_KEPT: usize = 16 << 20;
const MOST_LENT: usize = 256 << 20;

#[derive(Default)]
pub(super) struct Shelves {
    pub(super) kept: Shelf,
    pub(super) lent: Shelf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Kept(u64),
    Lent(u64),
}

#[derive(Default)]
pub(super) struct Shelf {
    by_age: BTreeMap<u64, (ImageKey, usize)>,
    next: u64,
    bytes: usize,
}

impl Shelf {
    fn put(&mut self, key: ImageKey, bytes: usize) -> u64 {
        self.next += 1;
        self.by_age.insert(self.next, (key, bytes));
        self.bytes += bytes;
        self.next
    }

    fn take(&mut self, at: u64) {
        if let Some((_, bytes)) = self.by_age.remove(&at) {
            self.bytes -= bytes;
        }
    }

    pub(super) fn take_oldest_over(&mut self, most: usize) -> Option<(ImageKey, usize)> {
        if self.bytes <= most && most > 0 {
            return None;
        }
        let (_, oldest) = self.by_age.pop_first()?;
        self.bytes -= oldest.1;
        Some(oldest)
    }
}

impl Shelves {
    pub(super) fn keep(&mut self, key: ImageKey, bytes: usize) -> Place {
        Place::Kept(self.kept.put(key, bytes))
    }

    pub(super) fn lend(&mut self, key: ImageKey, bytes: usize) -> Place {
        Place::Lent(self.lent.put(key, bytes))
    }

    pub(super) fn take(&mut self, place: Place) {
        match place {
            Place::Kept(at) => self.kept.take(at),
            Place::Lent(at) => self.lent.take(at),
        }
    }

    pub(super) fn take_oldest_lent(&mut self) -> Option<ImageKey> {
        self.lent.take_oldest_over(MOST_LENT).map(|(key, _)| key)
    }
}
