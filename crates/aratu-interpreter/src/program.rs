//! The functions that came as data, and how the program and they reach one another.

use std::fmt;

use crate::cpu::Cpu;
use crate::decode::{Here, decode};
use crate::op::{At, Op, Word};
use crate::{branch, bridge};

const PAGE: u64 = 0xfff;

/// A function as the compiler made it: its instructions, and what some of them refer to instead of what they say.
#[derive(Clone, Copy, Debug)]
pub struct Function<'a> {
    pub words: &'a [u32],
    pub references: &'a [Reference],
}

/// What the instruction with this number refers to. Those of a function are in the order of their numbers.
#[derive(Clone, Copy, Debug)]
pub struct Reference {
    pub word: u32,
    pub way: Way,
    pub to: Place,
}

/// How an instruction has an address: whole, as a call has it, or only its page, or only where it is in that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Whole,
    Page,
    InPage,
}

/// An address in the program, or a function that came with this one, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Address(u64),
    Function(u32),
}

/// Why functions cannot be run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Instruction { function: usize, word: usize },
    Reference { function: usize, word: usize },
    TooMany,
}

/// Functions that are ready to run, for as long as the process lives.
#[derive(Clone, Debug)]
pub struct Program {
    starts: Vec<u64>,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Instruction { function, word } => {
                write!(f, "instruction {word} of function {function} is not known")
            }
            Self::Reference { function, word } => {
                write!(
                    f,
                    "instruction {word} of function {function} refers to nothing"
                )
            }
            Self::TooMany => write!(f, "the program calls too many of these functions"),
        }
    }
}

impl std::error::Error for Refused {}

impl Program {
    /// Returns the first instruction that the interpreter does not know, if there is one.
    pub fn check(functions: &[Function<'_>]) -> Result<(), Refused> {
        for (number, function) in functions.iter().enumerate() {
            for index in 0..function.words.len() {
                read(function, (number, index), 0)?;
            }
        }
        Ok(())
    }

    /// Makes functions ready to run. They are what a compiler made for this very program, and each address is
    /// what they expect there.
    #[doc(hidden)]
    pub unsafe fn load(functions: &[Function<'_>]) -> Result<Self, Refused> {
        let count = functions.iter().map(|function| function.words.len()).sum();
        let mut ops: Vec<Op> = Vec::with_capacity(count);
        let mut start = ops.as_ptr();
        let starts: Vec<u64> = functions
            .iter()
            .map(|function| {
                let first = start as u64;
                start = start.wrapping_add(function.words.len());
                first
            })
            .collect();
        for (number, function) in functions.iter().enumerate() {
            let mut references = function.references.iter().peekable();
            for index in 0..function.words.len() {
                let mut op = read(function, (number, index), starts[number])?;
                let refers = |reference: &&Reference| reference.word as usize == index;
                while let Some(reference) = references.next_if(refers) {
                    let word = Word(function.words[index]);
                    let nowhere = Refused::Reference {
                        function: number,
                        word: index,
                    };
                    op = refer(op, word, reference, &starts, nowhere)?;
                }
                ops.push(op);
            }
            if let Some(left) = references.next() {
                return Err(Refused::Reference {
                    function: number,
                    word: left.word as usize,
                });
            }
        }
        ops.leak();
        Ok(Self { starts })
    }

    /// Returns the address that the program calls a function by, as it does its own.
    pub fn entry(&self, function: usize) -> Result<u64, Refused> {
        let start = *self.starts.get(function).ok_or(Refused::TooMany)?;
        bridge::entry_of(start).ok_or(Refused::TooMany)
    }
}

pub(crate) fn run(cpu: &mut Cpu, first: At) {
    let mut at = first;
    while !at.is_end() {
        at = (at.op().run)(cpu, at);
    }
}

fn read(
    function: &Function<'_>,
    (number, index): (usize, usize),
    start: u64,
) -> Result<Op, Refused> {
    let here = Here {
        start,
        index,
        count: function.words.len(),
    };
    decode(Word(function.words[index]), here).ok_or(Refused::Instruction {
        function: number,
        word: index,
    })
}

fn refer(
    op: Op,
    word: Word,
    reference: &Reference,
    starts: &[u64],
    nowhere: Refused,
) -> Result<Op, Refused> {
    let start_of = |number: u32| starts.get(number as usize).copied().ok_or(nowhere);
    let is_direct = branch::is_direct(word);
    let address = match reference.to {
        Place::Function(number) if is_direct => {
            return Ok(branch::to_function(word, start_of(number)?));
        }
        Place::Function(number) => bridge::entry_of(start_of(number)?).ok_or(Refused::TooMany)?,
        Place::Address(address) => address,
    };
    let number = match reference.way {
        Way::Whole if is_direct => return Ok(branch::to_address(word, address)),
        _ if is_direct => return Err(nowhere),
        Way::Whole => address,
        Way::Page => address & !PAGE,
        Way::InPage => address & PAGE,
    };
    Ok(Op { number, ..op })
}
