//! Whether an app can run what is in a patch, asked of the interpreter before anybody gets it.

use std::collections::HashSet;

use aratu_interpreter::{self as interpreter, Program as Interpreted, Refused};

use super::Impossible;
use super::pack::Packer;
use super::program::Program;
use crate::{Function, Reference, Root, To, Way, Words};

const INSTRUCTION: u64 = 4;

impl Packer<'_, '_> {
    pub(super) fn refuse_what_cannot_run(&self, roots: &[Root]) -> Result<(), Impossible> {
        let checked = Checked::new(self.between.store, &self.functions);
        if let Err(refused) = Interpreted::check(&checked) {
            let (Refused::Instruction { function, word } | Refused::Reference { function, word }) =
                refused
            else {
                return Err(Impossible::too_much(self.functions.len()));
            };
            let told = self.atom(self.order[function]).told();
            let mut words = checked.pieces[function].iter().flat_map(|(words, _)| words);
            let instruction = words.nth(word).copied();
            return Err(Impossible(format!(
                "{told} cannot be data for its instruction {word}, {:08x}",
                instruction.unwrap_or_default()
            )));
        }
        let of_data = self.data.pointers.iter().chain(&self.of_threads.pointers);
        let called = of_data.map(|(_, to)| *to);
        let called = called.chain(roots.iter().map(|root| To::Function(root.function)));
        let of_code = self
            .functions
            .iter()
            .flat_map(|function| &function.references);
        let of_code = of_code.filter(|reference| reference.way != Way::Whole);
        let called: HashSet<To> = called
            .chain(of_code.map(|reference| reference.to))
            .collect();
        let count = called
            .iter()
            .filter(|to| matches!(to, To::Function(_)))
            .count();
        if count > Interpreted::MOST_ENTRIES {
            return Err(Impossible::too_much(self.functions.len()));
        }
        Ok(())
    }
}

// The functions of a patch as an app will read them, but for the addresses.
struct Checked<'a> {
    functions: &'a [Function],
    pieces: Vec<Vec<(Vec<u32>, Option<u64>)>>,
}

impl<'a> Checked<'a> {
    fn new(store: &Program<'_>, functions: &'a [Function]) -> Self {
        let read = |piece: &Words| match piece {
            Words::Own(words) => (words.clone(), None),
            Words::OfProgram { start, count } => {
                let places = (0..u64::from(*count)).map(|word| start + word * INSTRUCTION);
                let words = places.map(|place| store.word(place).unwrap_or_default());
                (words.collect(), Some(*start))
            }
        };
        let pieces = functions
            .iter()
            .map(|function| function.pieces.iter().map(read).collect());
        Self {
            functions,
            pieces: pieces.collect(),
        }
    }
}

impl interpreter::Functions for Checked<'_> {
    fn count(&self) -> usize {
        self.functions.len()
    }

    fn read(&self, number: usize) -> interpreter::Function<'_> {
        let refers = |reference: &Reference| interpreter::Reference {
            word: reference.word,
            way: reference.way,
            to: match reference.to {
                To::Function(number) => interpreter::Place::Function(number),
                To::Program(_) | To::Data(_) | To::System(_) => interpreter::Place::Address(0),
            },
        };
        let pieces = self.pieces[number].iter();
        interpreter::Function {
            pieces: pieces
                .map(|(words, at)| interpreter::Piece { words, at: *at })
                .collect(),
            references: self.functions[number]
                .references
                .iter()
                .map(refers)
                .collect(),
        }
    }
}
