//! A function of a patch: what of it the program has, and what it refers to that the program does not say.

use super::Impossible;
use super::linked;
use super::pack::Packer;
use super::relocations::Sort;
use super::words::Piece;
use crate::{Function, Reference, To, Way, Words};

const INSTRUCTION: u64 = 4;

impl Packer<'_, '_> {
    pub(super) fn function(&mut self, number: usize) -> Result<Function, Impossible> {
        let atom = self.atom(number);
        let words = atom.content.as_chunks().0.iter().copied();
        let mut words: Vec<u32> = words.map(u32::from_le_bytes).collect();
        let before = self.between.before;
        let old = atom.name().and_then(|name| before.named.get(name).copied());
        let pieces = self.known.pieces_of(atom, old);
        let mut references = self.calls_of_itself(number, &words, &pieces)?;
        for reference in &atom.references {
            let word = (reference.at / INSTRUCTION) as usize;
            let (way, to) = match reference.sort {
                Sort::Whole => (Way::Whole, self.lead(reference)?),
                Sort::Page => (Way::Page, self.lead(reference)?),
                Sort::InPage => (Way::InPage, self.lead(reference)?),
                Sort::PageOfPlace => (Way::Page, self.place_with(reference)?),
                Sort::InPageOfPlace => (Way::InPage, self.place_with(reference)?),
                Sort::OfThread(part) => {
                    let away = self.distance_in_thread(reference)?;
                    words[word] = part.written_into(words[word], away);
                    continue;
                }
                Sort::Pointer | Sort::Apart | Sort::Unknown => {
                    return Err(Impossible::unknown_way(atom));
                }
            };
            if !self.is_said_by_program(word, &pieces, reference.sort, to) {
                let word = word as u32;
                references.push(Reference { word, way, to });
            }
        }
        references.sort_by_key(|reference| reference.word);
        let piece = |piece: Piece| match piece.in_program {
            Some(start) => Words::OfProgram {
                start,
                count: piece.words.len() as u32,
            },
            None => Words::Own(words[piece.words].to_vec()),
        };
        let mut names = atom.names.iter();
        let place = names.find_map(|name| self.between.now.place_of(name)?.single());
        Ok(Function {
            place: place.unwrap_or_default(),
            pieces: pieces.into_iter().map(piece).collect(),
            references,
        })
    }

    // The instructions of the program have the addresses that the linker wrote into them.
    fn is_said_by_program(&self, word: usize, pieces: &[Piece], sort: Sort, to: To) -> bool {
        let piece = &pieces[pieces.partition_point(|piece| piece.words.end <= word)];
        let (Some(start), To::Program(place)) = (piece.in_program, to) else {
            return false;
        };
        let at = start + (word - piece.words.start) as u64 * INSTRUCTION;
        let there = self.between.store.word(at);
        let said = there.and_then(|word| linked::said_by(word, at, sort));
        said == Some(linked::part_of(place, sort))
    }

    // One in the program would go on in the program, and these refer to nothing.
    fn calls_of_itself(
        &mut self,
        number: usize,
        words: &[u32],
        pieces: &[Piece],
    ) -> Result<Vec<Reference>, Impossible> {
        let atom = self.atom(number);
        let refers = |word: usize| {
            let at = word as u64 * INSTRUCTION;
            let references = &atom.references;
            references
                .binary_search_by_key(&at, |reference| reference.at)
                .is_ok()
        };
        let mut calls = Vec::new();
        let of_program = pieces.iter().filter(|piece| piece.in_program.is_some());
        for word in of_program.flat_map(|piece| piece.words.clone()) {
            let at = word as u64 * INSTRUCTION;
            let said = linked::said_by(words[word], at, Sort::Whole);
            let Some(said) = said.filter(|_| !refers(word)) else {
                continue;
            };
            if said != 0 {
                return Err(Impossible::unknown_way(atom));
            }
            calls.push(Reference {
                word: word as u32,
                way: Way::Whole,
                to: To::Function(self.number_of(number)),
            });
        }
        Ok(calls)
    }
}
