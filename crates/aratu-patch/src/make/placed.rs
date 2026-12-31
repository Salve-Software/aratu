//! The parts of a build where its linker put them, and whether the program has each of them as its object file says.

use super::atoms::{Atom, Atoms, Kind, Reference, Target};
use super::linked::{part_of, said_by};
use super::program::{Place, Program};
use super::relocations::Sort;

const INSTRUCTION: usize = 4;
const NO_EFFECT: u32 = 0xd503_201f;

pub(super) struct Placed<'a, 'b> {
    pub(super) program: &'b Program<'a>,
    atoms: &'b Atoms<'a>,
    places: Vec<Option<u64>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Said {
    Whole(u64),
    Page(u64),
    InPage(u64),
    Nothing,
}

impl Said {
    pub(super) fn of(word: u32, at: u64, sort: Sort) -> Option<Self> {
        match sort {
            Sort::Whole => Some(Self::Whole(jump(word, at)?)),
            Sort::Page | Sort::PageOfPlace => Some(Self::Page(said_by(word, at, Sort::Page)?)),
            _ => Some(Self::InPage(said_by(word, at, Sort::InPage)?)),
        }
    }

    pub(super) fn is_of(self, address: u64) -> bool {
        match self {
            Self::Whole(said) => said == address,
            Self::Page(said) => said == part_of(address, Sort::Page),
            Self::InPage(said) => said == part_of(address, Sort::InPage),
            Self::Nothing => true,
        }
    }

    pub(super) fn addresses(all: &[Self]) -> Vec<u64> {
        let mut addresses = Vec::new();
        for said in all {
            match said {
                Self::Whole(address) => addresses.push(*address),
                Self::Page(page) => addresses.extend(all.iter().filter_map(|other| match other {
                    Self::InPage(rest) => Some(page + rest),
                    _ => None,
                })),
                Self::InPage(_) | Self::Nothing => {}
            }
        }
        addresses
    }
}

impl<'a, 'b> Placed<'a, 'b> {
    pub(super) fn new(atoms: &'b Atoms<'a>, program: &'b Program<'a>) -> Self {
        let mut places = vec![None; atoms.all.len()];
        for (name, number) in &atoms.named {
            if let Some(place) = program.place_of(name).and_then(Place::single) {
                places[*number] = Some(place);
            }
        }
        Self {
            program,
            atoms,
            places,
        }
    }

    pub(super) fn atom(&self, number: usize) -> &'b Atom<'a> {
        &self.atoms.all[number]
    }

    pub(super) fn place_of(&self, number: usize) -> Option<u64> {
        self.places[number]
    }

    pub(super) fn is_at(&self, number: usize, place: u64) -> bool {
        let atom = self.atom(number);
        let has_it = || {
            let pointers: Vec<u64> = atom.references.iter().map(|one| one.at).collect();
            self.program.has(place, &atom.content, &pointers)
        };
        match self.places[number] {
            Some(known) => known == place,
            None => atom.kind == Kind::Constant && has_it(),
        }
    }

    // An archive also has parts that the linker did not need.
    pub(super) fn has_what_it_leads_to(&self, number: usize) -> bool {
        let is_there = |reference: &Reference<'_>| match reference.to {
            Target::Atom(other) => {
                self.places[other].is_some() || self.atom(other).names.is_empty()
            }
            Target::Name { .. } => true,
        };
        self.atom(number).references.iter().all(is_there)
    }

    pub(super) fn is_as_told(&self, number: usize) -> Result<(), String> {
        let atom = self.atom(number);
        let place = self.places[number].ok_or("it has no place")?;
        let mut references = atom.references.iter().peekable();
        for (at, word) in atom.words() {
            let expected = match references.next_if(|reference| reference.at == at) {
                None => word,
                Some(reference) => match self.value_of_thread(reference, word)? {
                    Some(expected) => expected,
                    None => continue,
                },
            };
            let there = self.program.word(place + at);
            if there != Some(expected) {
                let there = there.unwrap_or_default();
                return Err(told_at(
                    at,
                    &format!("is {there:08x} and not {expected:08x}"),
                ));
            }
        }
        for group in atom.groups_with_one_address() {
            let first = group[0];
            let is_of_thread = matches!(first.sort, Sort::OfThread(_));
            if let (Target::Atom(target), false) = (first.to, is_of_thread) {
                let said = group.iter().map(|one| self.said_at(place, one, target));
                let said: Option<Vec<Said>> = said.collect();
                let is_right = said.is_some_and(|said| self.leads_to(target, first.away, &said));
                let told = || format!("does not lead to {}", self.atom(target).told());
                is_right
                    .then_some(())
                    .ok_or_else(|| told_at(first.at, &told()))?;
            }
        }
        Ok(())
    }

    fn value_of_thread(&self, reference: &Reference<'_>, word: u32) -> Result<Option<u32>, String> {
        let (Sort::OfThread(part), Target::Atom(value)) = (reference.sort, reference.to) else {
            return Ok(None);
        };
        let mut names = self.atom(value).names.iter();
        let start = names.find_map(|name| self.program.place_of_thread(name));
        let start = start.ok_or("a value of a thread has no place")?;
        let place = start.wrapping_add_signed(reference.away);
        Ok(Some(part.written_into(word, place)))
    }

    fn leads_to(&self, target: usize, away: i64, said: &[Said]) -> bool {
        let known = self.places[target].map(|known| vec![known.wrapping_add_signed(away)]);
        let addresses = known.unwrap_or_else(|| Said::addresses(said));
        let is_right = |address: &u64| {
            let start = address.wrapping_add_signed(-away);
            self.is_at(target, start) && said.iter().all(|said| said.is_of(*address))
        };
        addresses.iter().any(is_right)
    }

    fn said_at(&self, place: u64, reference: &Reference<'_>, target: usize) -> Option<Said> {
        let at = place + reference.at;
        let word = self.program.word(at)?;
        let is_sum = word >> 22 == 0b10_0100_0100;
        match reference.sort {
            _ if word == NO_EFFECT => Some(Said::Nothing),
            _ if word & 0x9f00_0000 == 0x1000_0000 => Some(Said::Whole(near(word, at))),
            Sort::InPageOfPlace if !is_sum => Some(Said::Nothing),
            Sort::PageOfPlace => {
                let said = Said::of(word, at, Sort::Page)?;
                let known = self.places[target]?.wrapping_add_signed(reference.away);
                Some(if said.is_of(known) {
                    said
                } else {
                    Said::Nothing
                })
            }
            sort => Said::of(self.behind_a_detour(word, at, sort)?, at, sort),
        }
    }

    // Some processors have an error with an instruction at the end of a page, so a linker puts it somewhere else.
    fn behind_a_detour(&self, word: u32, at: u64, sort: Sort) -> Option<u32> {
        let is_moved = sort == Sort::InPage && word >> 26 == 0b00_0101;
        if is_moved {
            return self.program.word(jump(word, at)?);
        }
        Some(word)
    }
}

impl<'a> Atom<'a> {
    pub(super) fn words(&self) -> impl Iterator<Item = (u64, u32)> {
        let words = self.content.as_chunks::<INSTRUCTION>().0.iter();
        let words = words.map(|word| u32::from_le_bytes(*word));
        (0..).step_by(INSTRUCTION).zip(words)
    }

    pub(super) fn groups_with_one_address(&self) -> Vec<Vec<&Reference<'a>>> {
        let what = |reference: &Reference<'a>| {
            let is_kept = reference.sort.is_of_place();
            (reference.to, reference.away, is_kept)
        };
        let mut groups: Vec<Vec<&Reference<'a>>> = Vec::new();
        for reference in &self.references {
            let mut same = groups.iter_mut();
            match same.find(|group| what(group[0]) == what(reference)) {
                Some(group) => group.push(reference),
                None => groups.push(vec![reference]),
            }
        }
        groups
    }
}

pub(super) fn told_at(at: u64, told: &str) -> String {
    format!("instruction {} {told}", at / INSTRUCTION as u64)
}

pub(super) fn jump(word: u32, at: u64) -> Option<u64> {
    let away = i64::from((word << 6) as i32 >> 6) * INSTRUCTION as i64;
    (word >> 26 & 0b01_1111 == 0b00_0101).then(|| at.wrapping_add_signed(away))
}

fn near(word: u32, at: u64) -> u64 {
    let away = i64::from((word << 8) as i32 >> 13) << 2 | i64::from(word >> 29 & 3);
    at.wrapping_add_signed(away)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linker_writes_an_address_in_one_instruction_or_in_two() {
        let (page, rest) = (Said::Page(0x4000), Said::InPage(0x128));
        assert_eq!(Said::addresses(&[rest, page, Said::Nothing]), [0x4128]);
        assert!(page.is_of(0x4128) && rest.is_of(0x4128) && Said::Nothing.is_of(7));
        assert!(!page.is_of(0x5128) && !rest.is_of(0x4120));
        assert_eq!(near(0x30c4_1643, 0x10_0000), 0x8_82c9);
        assert_eq!(near(0x1000_0020, 0x1000), 0x1004);
        assert_eq!(jump(0x9400_0002, 0x1000), Some(0x1008));
        assert_eq!(jump(0x17ff_ffff, 0x1000), Some(0x0ffc));
        assert_eq!(jump(0xd65f_03c0, 0x1000), None);
    }
}
