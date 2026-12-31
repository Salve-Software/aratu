//! The functions that came as data, and how the program and they reach one another.

use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::{fmt, ptr};

use crate::cpu::Cpu;
use crate::decode::{Here, decode};
use crate::op::{At, Op, Word};
use crate::{branch, bridge};

const PAGE: u64 = 0xfff;

/// Functions that came as data. Each is read as it is called for the first time, and must be the same as when it was
/// checked.
pub trait Functions: Send + Sync {
    fn count(&self) -> usize;
    fn read(&self, number: usize) -> Function<'_>;
}

/// A function as the compiler made it: its instructions in pieces, and what some of them refer to instead of what they
/// say.
#[derive(Clone, Debug)]
pub struct Function<'a> {
    pub pieces: Vec<Piece<'a>>,
    pub references: Vec<Reference>,
}

/// Instructions that are one after another. If the program has them, `at` is where, and a call or the page of an address
/// is what it is there.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    pub words: &'a [u32],
    pub at: Option<u64>,
}

/// What the instruction with this number refers to. Those of a function are in the order of their numbers, and all else
/// that leaves it needs one.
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

/// A call that a thread is in: where it goes on in the program or in a library, or the instruction of a function that
/// came as data, by the numbers of both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called {
    Address(u64),
    Function { number: usize, word: usize },
}

/// Why functions cannot be run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    Instruction { function: usize, word: usize },
    Reference { function: usize, word: usize },
    TooMany,
}

/// Functions that can run, for as long as the process lives.
#[derive(Clone, Copy)]
pub struct Program(&'static Shared);

struct Shared {
    functions: Box<dyn Functions>,
    slots: OnceLock<Box<[Slot]>>,
    is_reading: Mutex<()>,
}

// From the operation that called a function of the program, or to what comes after a call.
pub(crate) enum WayBack {
    From(u64),
    To(u64),
}

// A function that was not called yet has no operations.
pub(crate) struct Slot {
    first: AtomicPtr<Op>,
    number: usize,
    of: &'static Shared,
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
    /// How many of its functions the program itself can call.
    pub const MOST_ENTRIES: usize = if cfg!(feature = "many-entries") {
        65_536
    } else {
        4_096
    };

    /// Returns the first instruction that the interpreter does not know, if there is one.
    pub fn check(functions: &dyn Functions) -> Result<(), Refused> {
        for number in 0..functions.count() {
            each(&functions.read(number), number, 0, |_, _, _| Ok(()))?;
        }
        Ok(())
    }

    /// Takes in functions that were checked. They are what a compiler made for this very program, and each address is
    /// what they expect there.
    #[doc(hidden)]
    pub unsafe fn load(functions: Box<dyn Functions>) -> Self {
        let count = functions.count();
        let shared: &'static Shared = Box::leak(Box::new(Shared {
            functions,
            slots: OnceLock::new(),
            is_reading: Mutex::new(()),
        }));
        let slot = |number| Slot {
            first: AtomicPtr::new(ptr::null_mut()),
            number,
            of: shared,
        };
        shared.slots.get_or_init(|| (0..count).map(slot).collect());
        Self(shared)
    }

    /// Returns the address that the program calls a function by, as it does its own.
    pub fn entry(&self, function: usize) -> Result<u64, Refused> {
        let slot = self.0.slot(function).ok_or(Refused::TooMany)?;
        bridge::entry_of(slot).ok_or(Refused::TooMany)
    }

    /// Returns the calls that this thread is in, the last one first, and no more than `most`.
    #[inline(never)]
    pub fn calls(&self, most: usize) -> Vec<Called> {
        let called = |way| match way {
            WayBack::From(operation) => self.0.function_with(operation),
            WayBack::To(next) => {
                let call = next.wrapping_sub(size_of::<Op>() as u64);
                let function = self.0.function_with(call);
                Some(function.unwrap_or(Called::Address(next)))
            }
        };
        let ways = bridge::calls::ways_back(most).into_iter();
        ways.filter_map(called).collect()
    }
}

impl Shared {
    fn slot(&'static self, number: usize) -> Option<&'static Slot> {
        self.slots.get()?.get(number)
    }

    fn function_with(&self, operation: u64) -> Option<Called> {
        self.slots.get()?.iter().find_map(|slot| {
            let first = slot.first.load(Ordering::Acquire) as u64;
            let word = operation.checked_sub(first)? as usize / size_of::<Op>();
            let is_there = first != 0 && word < self.functions.read(slot.number).count();
            is_there.then_some(Called::Function {
                number: slot.number,
                word,
            })
        })
    }
}

impl Slot {
    #[inline]
    pub(crate) fn first(&'static self) -> At {
        let first = self.first.load(Ordering::Acquire);
        if first.is_null() {
            return self.read();
        }
        At::from_address(first as u64)
    }

    #[cold]
    fn read(&'static self) -> At {
        let reading = self.of.is_reading.lock();
        let _reading = reading.unwrap_or_else(PoisonError::into_inner);
        let known = self.first.load(Ordering::Acquire);
        if !known.is_null() {
            return At::from_address(known as u64);
        }
        let function = self.of.functions.read(self.number);
        let mut ops: Vec<Op> = Vec::with_capacity(function.count());
        let start = ops.as_ptr() as u64;
        let read = each(&function, self.number, start, |op, word, reference| {
            ops.push(match reference {
                Some(reference) => self.refer(op, word, reference)?,
                None => op,
            });
            Ok(())
        });
        read.expect("functions that were checked");
        let first = ops.leak().as_mut_ptr();
        self.first.store(first, Ordering::Release);
        At::from_address(first as u64)
    }

    fn refer(&self, op: Op, word: Word, reference: &Reference) -> Result<Op, Refused> {
        let nowhere = Refused::Reference {
            function: self.number,
            word: reference.word as usize,
        };
        let slot_of = |number: u32| self.of.slot(number as usize).ok_or(nowhere);
        let is_direct = branch::is_direct(word);
        let address = match reference.to {
            Place::Function(number) if is_direct => {
                return Ok(branch::to_function(word, slot_of(number)?));
            }
            Place::Function(number) => {
                bridge::entry_of(slot_of(number)?).ok_or(Refused::TooMany)?
            }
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
}

pub(crate) fn run(cpu: &mut Cpu, first: At) {
    let mut at = first;
    while !at.is_end() {
        at = (at.op().run)(cpu, at);
    }
}

impl Function<'_> {
    fn count(&self) -> usize {
        self.pieces.iter().map(|piece| piece.words.len()).sum()
    }

    fn words(&self) -> impl Iterator<Item = (Word, Option<u64>)> {
        self.pieces.iter().flat_map(|piece| {
            let places = (0..).map(|index| Some(piece.at? + 4 * index));
            piece.words.iter().map(|word| Word(*word)).zip(places)
        })
    }
}

fn each<'a>(
    function: &'a Function<'_>,
    number: usize,
    start: u64,
    mut take: impl FnMut(Op, Word, Option<&'a Reference>) -> Result<(), Refused>,
) -> Result<(), Refused> {
    let count = function.count();
    let mut references = function.references.iter().peekable();
    for (index, (word, at)) in function.words().enumerate() {
        let reference = references.next_if(|reference| reference.word as usize == index);
        let here = Here {
            start,
            index,
            count,
            at,
            leads_away: reference.is_some(),
        };
        let op = decode(word, here).ok_or(Refused::Instruction {
            function: number,
            word: index,
        })?;
        take(op, word, reference)?;
    }
    match references.next() {
        None => Ok(()),
        Some(left) => Err(Refused::Reference {
            function: number,
            word: left.word as usize,
        }),
    }
}
