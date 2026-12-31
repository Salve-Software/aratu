//! Finds the instructions of a function among those that the program has. A correction leaves most of them as they were,
//! and a function that only leads to others all of them.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use super::atoms::{Atom, Atoms};
use super::linked::Placed;
use super::program::Program;

const INSTRUCTION: usize = 4;
const LEAST_NEARBY: usize = 2;
const LEAST_ELSEWHERE: usize = 4;
const MOST_TRIED: usize = 64;
const NOWHERE: Sign = Sign {
    word: 0,
    how: u32::MAX,
};

// An instruction without the address that a linker writes into it, and how it refers to that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Sign {
    word: u32,
    how: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Piece {
    pub(super) words: Range<usize>,
    pub(super) in_program: Option<u64>,
}

pub(super) struct Known {
    signs: Vec<Sign>,
    parts: Vec<Part>,
    places: Vec<(u64, u32)>,
}

struct Part {
    start: usize,
    atom: usize,
    place: u64,
}

impl Known {
    pub(super) fn of(before: &Atoms<'_>, store: &Program<'_>, functions: &[Placed]) -> Self {
        let mut this = Self {
            signs: Vec::new(),
            parts: Vec::new(),
            places: Vec::new(),
        };
        for Placed {
            atom: number,
            place,
        } in functions
        {
            let atom = &before.all[*number];
            let Some(linked) = store.bytes(*place, atom.content.len()) else {
                continue;
            };
            this.parts.push(Part {
                start: this.signs.len(),
                atom: *number,
                place: *place,
            });
            let linked = linked.as_chunks::<INSTRUCTION>().0.iter();
            let signs = signs_of(atom).into_iter().zip(linked);
            this.signs.extend(signs.map(|((sign, kept), linked)| {
                let is_as_written = u32::from_le_bytes(*linked) & kept == sign.word;
                if is_as_written { sign } else { NOWHERE }
            }));
            this.signs.push(NOWHERE);
        }
        let windows = this.signs.windows(LEAST_ELSEWHERE).zip(0..);
        let windows = windows.filter(|(window, _)| !window.contains(&NOWHERE));
        this.places = windows
            .map(|(window, at)| (number_of(window), at))
            .collect();
        this.places.sort_unstable();
        this
    }

    // From the first instruction to the last, always with the longest part that goes on from there.
    pub(super) fn pieces_of(&self, atom: &Atom<'_>, twin: Option<usize>) -> Vec<Piece> {
        let signs: Vec<Sign> = signs_of(atom).into_iter().map(|(sign, _)| sign).collect();
        let twin = twin.and_then(|twin| self.parts.iter().find(|part| part.atom == twin));
        let mut near = twin.map_or(self.signs.len(), |part| part.start);
        let (mut pieces, mut at, mut own) = (Vec::new(), 0, 0);
        while at < signs.len() {
            let left = &signs[at..];
            let nearby = [near, near + (at - own)].map(|place| (self.length(place, left), place));
            let elsewhere = self.with_the_same_start(left);
            let elsewhere = elsewhere.map(|place| (self.length(place, left), place));
            let elsewhere = elsewhere
                .max()
                .filter(|(length, _)| *length >= LEAST_ELSEWHERE);
            let nearby = nearby
                .into_iter()
                .max()
                .filter(|(length, _)| *length >= LEAST_NEARBY);
            let is_longer =
                |other: &(usize, usize)| nearby.is_none_or(|(length, _)| other.0 > length + 2);
            let Some((length, place)) = elsewhere.filter(is_longer).or(nearby) else {
                at += 1;
                continue;
            };
            if own < at {
                pieces.push(Piece {
                    words: own..at,
                    in_program: None,
                });
            }
            pieces.push(Piece {
                words: at..at + length,
                in_program: Some(self.place_of(place)),
            });
            at += length;
            (own, near) = (at, place + length);
        }
        if own < at {
            pieces.push(Piece {
                words: own..at,
                in_program: None,
            });
        }
        pieces
    }

    fn length(&self, place: usize, signs: &[Sign]) -> usize {
        let there = self.signs.get(place..).unwrap_or_default().iter();
        let pairs = there.zip(signs);
        pairs
            .take_while(|(there, sign)| there == sign && **there != NOWHERE)
            .count()
    }

    fn with_the_same_start(&self, signs: &[Sign]) -> impl Iterator<Item = usize> {
        let number = signs.get(..LEAST_ELSEWHERE).map(number_of);
        let first = number.map(|number| self.places.partition_point(|(other, _)| *other < number));
        let from = first.unwrap_or(self.places.len());
        let same = self.places[from..].iter().take(MOST_TRIED);
        let same = same.take_while(move |(other, _)| Some(*other) == number);
        same.map(|(_, place)| *place as usize)
    }

    fn place_of(&self, sign: usize) -> u64 {
        let part = self.parts.partition_point(|part| part.start <= sign) - 1;
        let Part { start, place, .. } = self.parts[part];
        place + ((sign - start) * INSTRUCTION) as u64
    }
}

fn signs_of(atom: &Atom<'_>) -> Vec<(Sign, u32)> {
    let mut references = atom.references.iter().peekable();
    let words = atom.content.as_chunks::<INSTRUCTION>().0.iter().enumerate();
    let sign = |(index, word): (usize, &[u8; INSTRUCTION])| {
        let at = (index * INSTRUCTION) as u64;
        let reference = references.next_if(|reference| reference.at == at);
        let kept = reference.map_or(u32::MAX, |reference| reference.sort.kept_by_linker());
        let how = reference.map_or(0, |reference| reference.sort.number());
        let word = u32::from_le_bytes(*word) & kept;
        (Sign { word, how }, kept)
    };
    words.map(sign).collect()
}

fn number_of(signs: &[Sign]) -> u64 {
    let mut hasher = DefaultHasher::new();
    signs.hash(&mut hasher);
    hasher.finish()
}
