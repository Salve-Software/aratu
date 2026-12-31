//! What is in a patch.

use std::fmt;

pub use aratu_interpreter::Way;

/// What changed in a program, for one build of it alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Patch {
    /// A later one has a larger number.
    pub number: u32,
    /// Whether it only fits a program that has done nothing yet, and not one that runs.
    pub needs_a_start: bool,
    /// What the linker calls that build.
    pub build: Vec<u8>,
    /// What it calls the one with the changes, which nobody gets. Its symbols have the names of these functions.
    pub new_build: Vec<u8>,
    pub roots: Vec<Root>,
    pub functions: Vec<Function>,
    pub data: Data,
    /// Those of the system that the program itself does not load.
    pub libraries: Vec<String>,
    pub of_system: Vec<OfSystem>,
}

/// A function that takes the place of the one that is called by this name from outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub name: String,
    pub function: u32,
    /// Where the program has the one whose place it takes. It is 0 if that is not known.
    pub place: u64,
}

/// A function that changed, or that leads to one: its instructions in pieces, and what some of them refer to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Where the build with the changes has it. It is 0 if that is not known.
    pub place: u64,
    pub pieces: Vec<Words>,
    pub references: Vec<Reference>,
}

/// Instructions one after another: new ones, or some that the program has. Those call what they call there, and refer to
/// the same, unless the function says something else of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Words {
    Own(Vec<u32>),
    OfProgram { start: u64, count: u32 },
}

impl Words {
    pub fn count(&self) -> usize {
        match self {
            Self::Own(words) => words.len(),
            Self::OfProgram { count, .. } => *count as usize,
        }
    }
}

impl Function {
    pub fn count(&self) -> usize {
        self.pieces.iter().map(Words::count).sum()
    }
}

/// What the instruction with this number refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference {
    pub word: u32,
    pub way: Way,
    pub to: To,
}

/// A place in the program, by its distance from where that begins, or one of the patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum To {
    Program(u64),
    Function(u32),
    Data(u64),
    System(u32),
}

/// What functions of the patch read and write that the program does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Data {
    pub bytes: Vec<u8>,
    /// With the zeros that come after the bytes.
    pub size: u64,
    pub pointers: Vec<(u64, To)>,
    pub of_thread: OfThread,
}

/// The part of the data that each thread has a copy of, and for each of its values the place that it is asked for at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfThread {
    pub start: u64,
    pub size: u64,
    pub places: Vec<(u64, u64)>,
}

/// A function or a value of the system, by its name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OfSystem {
    pub name: String,
    pub may_be_missing: bool,
}

/// The bytes are not a patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

impl fmt::Display for Damaged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "this is not a patch, or it is damaged")
    }
}

impl std::error::Error for Damaged {}
