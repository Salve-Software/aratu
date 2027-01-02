//! All of a program as data, as if each of its functions had changed. So its tests are those of the interpreter, too.

use aratu_interpreter::{Function, Functions, Piece, Place, Program, Reference, Way};

use super::atoms::{self, Atom, Atoms, Kind, Target};
use super::compare::Compared;
use super::relocations::Sort;

impl Compared {
    // The values of threads are those of the program where no new ones have a place, and lead to its functions.
    pub(super) fn with_all_changed(atoms: &Atoms<'_>, has_new_values_of_threads: bool) -> Self {
        let atoms = &atoms.all;
        let stays = |atom: &Atom<'_>| {
            atom.kind == Kind::Code
                || atom.kind == Kind::StartOfThread && !has_new_values_of_threads
        };
        let mut is_changed: Vec<bool> = atoms.iter().map(can_be_data).collect();
        let mut is_done = false;
        while !is_done {
            is_done = true;
            for (number, atom) in atoms.iter().enumerate() {
                let leads_to_one = |reference: &atoms::Reference<'_>| match reference.to {
                    Target::Atom(other) => is_changed[other],
                    Target::Name { .. } => false,
                };
                let may_change = !is_changed[number] && !stays(atom);
                if may_change && atom.references.iter().any(leads_to_one) {
                    is_changed[number] = true;
                    is_done = false;
                }
            }
        }
        let twins = is_changed.iter().enumerate();
        let twins = twins.map(|(number, is_changed)| {
            let itself = (!is_changed).then_some(number);
            itself.into_iter().collect()
        });
        Self {
            twins: twins.collect(),
        }
    }
}

// What the system wrote by hand can have instructions that no compiler makes, and stays.
fn can_be_data(atom: &Atom<'_>) -> bool {
    let is_function = atom.kind == Kind::Code && atom.end_of_app().is_none();
    is_function && Program::check(&Alone::from(atom)).is_ok()
}

struct Alone {
    words: Vec<u32>,
    references: Vec<Reference>,
}

impl From<&Atom<'_>> for Alone {
    fn from(atom: &Atom<'_>) -> Self {
        let words = atom.content.as_chunks().0.iter().copied();
        let refers = |reference: &atoms::Reference<'_>| {
            let way = match reference.sort {
                Sort::Whole => Way::Whole,
                Sort::Page | Sort::PageOfPlace => Way::Page,
                Sort::InPage | Sort::InPageOfPlace => Way::InPage,
                _ => return None,
            };
            Some(Reference {
                word: (reference.at / 4) as u32,
                way,
                to: Place::Address(0),
            })
        };
        Self {
            words: words.map(u32::from_le_bytes).collect(),
            references: atom.references.iter().filter_map(refers).collect(),
        }
    }
}

impl Functions for Alone {
    fn count(&self) -> usize {
        1
    }

    fn read(&self, _: usize) -> Function<'_> {
        let words = &self.words;
        Function {
            pieces: vec![Piece { words, at: None }],
            references: self.references.clone(),
        }
    }
}
