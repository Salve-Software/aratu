//! The runs composed so far, found again by what they show.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use aratu_scene::Rgba;

use super::{RunContent, RunGlyph, RunPlace};

fn hash_of(color: Rgba, letters: &[RunGlyph]) -> u64 {
    let mix =
        |hash: u64, part: u64| (hash.rotate_left(5) ^ part).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let four = |parts: [u16; 4]| {
        let [a, b, c, d] = parts.map(u64::from);
        a | b << 16 | c << 32 | d << 48
    };
    let mut hash = u64::from(u32::from_le_bytes(color.0));
    for letter in letters {
        let [x, y] = letter.at;
        hash = mix(mix(hash, four(letter.region)), four([x, y, 0, 0]));
    }
    hash ^ hash >> 32
}

#[derive(Default)]
struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("only `u64` keys");
    }

    fn write_u64(&mut self, key: u64) {
        self.0 = key;
    }
}

struct RunImage {
    hash: u64,
    color: Rgba,
    letters: Box<[RunGlyph]>,
    place: RunPlace,
    nodes: u32,
    leaving: bool,
}

#[derive(Default)]
pub(super) struct Pictures {
    all: Vec<RunImage>,
    vacant: Vec<u32>,
    index: HashMap<u64, u32, BuildHasherDefault<IdentityHasher>>,
    leaving: Vec<u32>,
}

impl Pictures {
    pub(super) fn forget_glyphs(&mut self) {
        self.index.clear();
    }

    pub(super) fn place(&self, picture: u32) -> RunPlace {
        self.all[picture as usize].place
    }

    #[cfg(not(stills))]
    pub(super) fn content(&self, picture: u32) -> RunContent<'_> {
        let RunImage {
            color,
            letters,
            place,
            ..
        } = &self.all[picture as usize];
        let [_, _, width, height] = place.region.map(u32::from);
        RunContent {
            color: *color,
            glyphs: letters,
            size: [width, height],
        }
    }

    pub(super) fn acquire(&mut self, run: RunContent) -> Option<u32> {
        let id = *self.index.get(&hash_of(run.color, run.glyphs))?;
        let picture = &mut self.all[id as usize];
        if picture.color != run.color || *picture.letters != *run.glyphs {
            return None;
        }
        picture.nodes += 1;
        Some(id)
    }

    pub(super) fn insert(&mut self, run: RunContent, place: RunPlace) -> u32 {
        let hash = hash_of(run.color, run.glyphs);
        let picture = RunImage {
            hash,
            color: run.color,
            letters: run.glyphs.into(),
            place,
            nodes: 1,
            leaving: false,
        };
        let id = if let Some(id) = self.vacant.pop() {
            self.all[id as usize] = picture;
            id
        } else {
            self.all.push(picture);
            self.all.len() as u32 - 1
        };
        self.index.insert(hash, id);
        id
    }

    pub(super) fn release(&mut self, picture: u32) {
        let left = &mut self.all[picture as usize];
        left.nodes -= 1;
        if left.nodes == 0 && !left.leaving {
            left.leaving = true;
            self.leaving.push(picture);
        }
    }

    pub(super) fn remove_released(&mut self, mut each: impl FnMut(RunPlace)) {
        for id in self.leaving.drain(..) {
            let picture = &mut self.all[id as usize];
            picture.leaving = false;
            if picture.nodes > 0 {
                continue;
            }
            each(picture.place);
            picture.letters = Box::default();
            if self.index.get(&picture.hash) == Some(&id) {
                self.index.remove(&picture.hash);
            }
            self.vacant.push(id);
        }
    }

    #[cfg(not(stills))]
    pub(super) fn on_page(&self, page: usize) -> Vec<(u32, RunPlace)> {
        let shown = self.all.iter().zip(0..);
        let shown = shown.filter(|(picture, _)| picture.nodes > 0 && picture.place.page == page);
        shown.map(|(picture, id)| (id, picture.place)).collect()
    }

    #[cfg(not(stills))]
    pub(super) fn move_to(&mut self, picture: u32, place: RunPlace) {
        self.all[picture as usize].place = place;
    }
}
