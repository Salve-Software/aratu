//! What the linker wrote into the instructions of the program: which addresses they have, and so where it put what has no
//! name there, as a constant or the way to a function of the system.

use std::collections::HashMap;

use super::atoms::{Atom, Atoms, Kind, Target};
use super::program::Program;
use super::relocations::Sort;

const INSTRUCTION: usize = 4;
const PAGE: u64 = 0xfff;

#[derive(Default)]
pub(super) struct Linked<'a> {
    pub(super) functions: Vec<Placed>,
    pub(super) constants: HashMap<usize, u64>,
    pub(super) calls: HashMap<&'a str, u64>,
    pub(super) slots: HashMap<&'a str, u64>,
}

pub(super) struct Placed {
    pub(super) atom: usize,
    pub(super) place: u64,
}

#[derive(Default)]
struct Halves {
    page: Option<u64>,
    rest: Option<u64>,
}

impl Halves {
    fn add(&mut self, sort: Sort, said: u64) {
        match sort {
            Sort::Page | Sort::PageOfPlace => self.page = Some(said),
            _ => self.rest = Some(said),
        }
    }

    fn whole(&self) -> Option<u64> {
        Some(self.page? + self.rest?)
    }
}

impl<'a> Linked<'a> {
    pub(super) fn of(before: &Atoms<'a>, store: &Program<'_>) -> Self {
        let mut this = Self::default();
        let mut constants: HashMap<(usize, i64), Halves> = HashMap::new();
        let mut slots: HashMap<&'a str, Halves> = HashMap::new();
        for (number, atom) in before.all.iter().enumerate() {
            let is_function = atom.kind == Kind::Code && !atom.is_cut_out();
            let place = is_function
                .then(|| place_of(before, store, number))
                .flatten();
            let Some(place) = place else {
                continue;
            };
            this.functions.push(Placed {
                atom: number,
                place,
            });
            for reference in &atom.references {
                let at = place + reference.at;
                let index = (reference.at as usize / INSTRUCTION) * INSTRUCTION;
                let written = atom.content.get(index..index + INSTRUCTION);
                let there = store.bytes(at, INSTRUCTION).and_then(word_in);
                let kept = reference.sort.kept_by_linker();
                let is_as_written = |there: &u32| written.and_then(word_in) == Some(there & kept);
                let Some(there) = there.filter(is_as_written) else {
                    continue;
                };
                let Some(said) = said_by(there, at, reference.sort) else {
                    continue;
                };
                match (reference.sort, reference.to) {
                    (Sort::Whole, Target::Name { name, .. }) if reference.away == 0 => {
                        this.calls.insert(name, said);
                    }
                    (Sort::Page | Sort::InPage, Target::Atom(to)) => {
                        let halves = constants.entry((to, reference.away)).or_default();
                        halves.add(reference.sort, said);
                    }
                    (Sort::PageOfPlace | Sort::InPageOfPlace, Target::Name { name, .. }) => {
                        slots.entry(name).or_default().add(reference.sort, said);
                    }
                    _ => {}
                }
            }
        }
        let known = constants.iter().filter_map(|((atom, away), halves)| {
            let place = halves.whole()?.checked_add_signed(-away)?;
            Some((*atom, place))
        });
        this.constants = known.collect();
        let known = slots
            .iter()
            .filter_map(|(name, halves)| Some((*name, halves.whole()?)));
        this.slots = known.collect();
        this
    }
}

fn place_of(before: &Atoms<'_>, store: &Program<'_>, number: usize) -> Option<u64> {
    let atom: &Atom<'_> = &before.all[number];
    let mut names = atom
        .names
        .iter()
        .filter(|name| before.named.get(*name) == Some(&number));
    names.find_map(|name| store.place_of(name)?.single())
}

fn word_in(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

// The address that an instruction has of itself, or its part of one. A jump could also be one inside of the function.
pub(super) fn said_by(word: u32, at: u64, sort: Sort) -> Option<u64> {
    let signed = |high: u32, low: u32| i64::from((word << (31 - high)) as i32 >> (31 - high + low));
    match sort {
        Sort::Whole => (word >> 26 == 0b10_0101).then(|| at.wrapping_add_signed(4 * signed(25, 0))),
        Sort::Page | Sort::PageOfPlace => {
            let pages = signed(23, 5) << 2 | i64::from(word >> 29 & 3);
            let is_one = word >> 31 == 1 && word >> 24 & 0x1f == 0b1_0000;
            is_one.then(|| (at & !PAGE).wrapping_add_signed(pages << 12))
        }
        Sort::InPage | Sort::InPageOfPlace => {
            let number = u64::from(word >> 10 & PAGE as u32);
            let (is_vector, size) = (word >> 26 & 1 == 1, word >> 30);
            let shift = if is_vector && word >> 23 & 1 == 1 {
                4
            } else {
                size
            };
            let is_sum = word >> 22 & 0x1ff == 0b0_0100_0100;
            let is_access = word >> 27 & 7 == 0b111 && word >> 24 & 3 == 0b01;
            is_sum
                .then_some(number)
                .or(is_access.then_some(number << shift))
        }
        _ => None,
    }
}

pub(super) fn part_of(place: u64, sort: Sort) -> u64 {
    match sort {
        Sort::Page | Sort::PageOfPlace => place & !PAGE,
        Sort::InPage | Sort::InPageOfPlace => place & PAGE,
        _ => place,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instruction_says_which_address_it_has() {
        for (word, at, sort, said) in [
            (0x9400_0002, 0x1000, Sort::Whole, Some(0x1008)),
            (0x97ff_ffff, 0x1000, Sort::Whole, Some(0x0ffc)),
            (0x1400_0002, 0x1000, Sort::Whole, None),
            (0xb000_0008, 0x1234, Sort::Page, Some(0x2000)),
            (0x9000_0028, 0x1234, Sort::Page, Some(0x5000)),
            (0x9100_4108, 0x1000, Sort::InPage, Some(0x10)),
            (0xf940_0908, 0x1000, Sort::InPage, Some(0x10)),
            (0x3dc0_0500, 0x1000, Sort::InPage, Some(0x10)),
            (0x3940_4108, 0x1000, Sort::InPage, Some(0x10)),
            (0x9140_4108, 0x1000, Sort::InPage, None),
        ] {
            assert_eq!(said_by(word, at, sort), said, "{word:08x}");
        }
    }
}
