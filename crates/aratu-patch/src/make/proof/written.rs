//! The instructions of a function as an app has them with a patch, and where each of them leads.

use super::INSTRUCTION;
use crate::make::atoms::Reference;
use crate::make::placed::{Placed, Said, told_at};
use crate::{Function, To, Way, Words};

pub(super) struct Written<'p> {
    function: &'p Function,
    pub(super) words: Vec<(u32, Option<u64>)>,
}

impl<'p> Written<'p> {
    pub(super) fn of(function: &'p Function, store: &Placed<'_, '_>) -> Self {
        let mut words = Vec::with_capacity(function.count());
        for piece in &function.pieces {
            match piece {
                Words::Own(own) => words.extend(own.iter().map(|word| (*word, None))),
                Words::OfProgram { start, count } => {
                    let places = (0..u64::from(*count)).map(|word| start + word * INSTRUCTION);
                    let word = |at: u64| (store.program.word(at).unwrap_or_default(), Some(at));
                    words.extend(places.map(word));
                }
            }
        }
        Self { function, words }
    }

    pub(super) fn count_of_references(&self) -> usize {
        self.function.references.len()
    }

    pub(super) fn leads(&self, at: u64) -> Option<(Way, To)> {
        let (word, references) = ((at / INSTRUCTION) as u32, &self.function.references);
        let found = references.binary_search_by_key(&word, |reference| reference.word);
        let found = &references[found.ok()?];
        Some((found.way, found.to))
    }

    // Where the patch says nothing of an instruction, it leads to where the linker of the store had it lead.
    pub(super) fn where_all_lead(&self, group: &[&Reference<'_>]) -> Result<Vec<To>, String> {
        let (mut told, mut said) = (Vec::new(), Vec::new());
        for reference in group {
            if let Some((_, to)) = self.leads(reference.at) {
                told.push(to);
                continue;
            }
            let (word, at) = self.words[(reference.at / INSTRUCTION) as usize];
            let part = at.and_then(|at| Said::of(word, at, reference.sort));
            said.push(part.ok_or_else(|| told_at(reference.at, "leads nowhere"))?);
        }
        let mut candidates = match told.first() {
            Some(first) if told.iter().all(|to| to == first) => vec![*first],
            Some(_) => Vec::new(),
            None => Said::addresses(&said)
                .into_iter()
                .map(To::Program)
                .collect(),
        };
        candidates.retain(|to| match to {
            To::Program(place) => said.iter().all(|said| said.is_of(*place)),
            _ => said.is_empty(),
        });
        Ok(candidates)
    }
}
