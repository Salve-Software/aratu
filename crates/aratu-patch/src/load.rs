//! A patch as a part of the program that runs.

use std::alloc::{Layout, alloc_zeroed, handle_alloc_error};
use std::ffi::{CString, c_char, c_int, c_void};
use std::{fmt, ptr, slice};

use aratu_interpreter::{self as interpreter, Piece, Place, Program};

use crate::build::build_of;
use crate::patch::{Data, Function, OfSystem, Patch, Reference, Root, To, Words};

#[cfg(target_vendor = "apple")]
const EVERYWHERE: *mut c_void = ptr::without_provenance_mut(-2_isize as usize);
#[cfg(not(target_vendor = "apple"))]
const EVERYWHERE: *mut c_void = ptr::null_mut();

const NOW: c_int = 2;
const INSTRUCTION: u64 = 4;

unsafe extern "C" {
    fn dlopen(name: *const c_char, how: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// The functions of a patch, which can be called for as long as the process lives.
pub struct Loaded {
    entries: Vec<(String, [u64; 2])>,
    code: Program,
    places: Vec<u64>,
    new_build: Vec<u8>,
}

/// A call that a thread is in, by where it goes on, or by where the build with the changes has the function that calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called {
    Address(u64),
    New(u64),
}

/// Why a patch does not become a part of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is for another build of the program.
    OtherBuild,
    Code(interpreter::Refused),
    /// The system has nothing with this name.
    Missing(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherBuild => write!(f, "the patch is for another build of the app"),
            Self::Code(refused) => write!(f, "{refused}"),
            Self::Missing(name) => write!(f, "the system has no {name}"),
        }
    }
}

impl std::error::Error for Refused {}

impl From<interpreter::Refused> for Refused {
    fn from(refused: interpreter::Refused) -> Self {
        Self::Code(refused)
    }
}

impl Loaded {
    /// The address of the function that takes the place of the one with this name.
    pub fn entry(&self, name: &str) -> Option<u64> {
        let mut entries = self.entries();
        entries.find(|(of, _)| *of == name).map(|(_, entry)| entry)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, u64)> {
        let entries = self.entries.iter();
        entries.map(|(name, [_, entry])| (name.as_str(), *entry))
    }

    /// The functions of the program whose places the entries take.
    pub fn replaced(&self) -> impl Iterator<Item = (&str, u64)> {
        let entries = self.entries.iter();
        entries.map(|(name, [before, _])| (name.as_str(), *before))
    }

    /// What the linker calls the build with the changes.
    pub fn new_build(&self) -> &[u8] {
        &self.new_build
    }

    /// The calls that this thread is in, the last one first, and no more than `most`.
    pub fn calls(&self, most: usize) -> Vec<Called> {
        let called = |call| match call {
            interpreter::Called::Address(address) => Some(Called::Address(address)),
            interpreter::Called::Function { number, word } => {
                let place = self.places[number];
                (place != 0).then(|| Called::New(place + word as u64 * INSTRUCTION))
            }
        };
        let calls = self.code.calls(most).into_iter();
        calls.filter_map(called).collect()
    }
}

impl Data {
    /// What the start of the data can be divided by, and the most that a part of it may ask for.
    pub const ALIGNMENT: u64 = 128;
}

impl Patch {
    /// Makes the patch a part of the program that begins at `program`. That is this very one, and has run none of the
    /// functions of the patch.
    #[doc(hidden)]
    pub unsafe fn load(self, program: *const u8) -> Result<Loaded, Refused> {
        // SAFETY: the caller promises that the program is there.
        if unsafe { build_of(program) } != Some(&self.build) {
            return Err(Refused::OtherBuild);
        }
        let libraries = self.libraries.iter().map(|name| open(name));
        let mut places = vec![EVERYWHERE];
        places.extend(libraries.collect::<Result<Vec<_>, _>>()?);
        let find = |one| find(one, &places);
        let of_system: Vec<u64> = self.of_system.iter().map(find).collect::<Result<_, _>>()?;
        let data = room_for(&self.data);
        // SAFETY: the room is as large as the data, and nobody else knows it yet.
        unsafe { data.copy_from_nonoverlapping(self.data.bytes.as_ptr(), self.data.bytes.len()) };
        let addresses = Addresses {
            program: program as u64,
            data: data as u64,
            of_system,
        };
        let places = self
            .functions
            .iter()
            .map(|function| function.place)
            .collect();
        let code = Box::new(Code {
            functions: self.functions,
            addresses: addresses.clone(),
        });
        // SAFETY: whoever loads a patch promises that it is for this program.
        let code = unsafe { Program::load(code) };
        for (at, to) in &self.data.pointers {
            let address = match addresses.place_of(*to) {
                Place::Address(address) => address,
                Place::Function(number) => code.entry(number as usize)?,
            };
            // SAFETY: a patch that was read has its pointers inside of its data.
            unsafe {
                data.add(*at as usize)
                    .cast::<u64>()
                    .write_unaligned(address);
            }
        }
        #[cfg(all(target_vendor = "apple", target_arch = "aarch64"))]
        // SAFETY: the data is as the patch says, and stays where it is.
        unsafe {
            crate::threads::prepare(data, &self.data.of_thread);
        }
        let entry = |root: Root| {
            let before = addresses.program.wrapping_add(root.place);
            Ok((root.name, [before, code.entry(root.function as usize)?]))
        };
        let entries = self.roots.into_iter().map(entry);
        Ok(Loaded {
            entries: entries.collect::<Result<_, Refused>>()?,
            code,
            places,
            new_build: self.new_build,
        })
    }
}

#[derive(Clone)]
struct Addresses {
    program: u64,
    data: u64,
    of_system: Vec<u64>,
}

impl Addresses {
    fn place_of(&self, to: To) -> Place {
        match to {
            To::Program(place) => Place::Address(self.program + place),
            To::Function(number) => Place::Function(number),
            To::Data(place) => Place::Address(self.data + place),
            To::System(number) => Place::Address(self.of_system[number as usize]),
        }
    }
}

struct Code {
    functions: Vec<Function>,
    addresses: Addresses,
}

impl interpreter::Functions for Code {
    fn count(&self) -> usize {
        self.functions.len()
    }

    fn read(&self, number: usize) -> interpreter::Function<'_> {
        let function = &self.functions[number];
        let refers = |reference: &Reference| interpreter::Reference {
            word: reference.word,
            way: reference.way,
            to: self.addresses.place_of(reference.to),
        };
        let piece = |piece| match piece {
            &Words::OfProgram { start, count } => {
                let at = self.addresses.program + start;
                // SAFETY: the program that the patch is for has these instructions there.
                let words = unsafe { slice::from_raw_parts(at as *const u32, count as usize) };
                let at = Some(at);
                Piece { words, at }
            }
            Words::Own(words) => Piece { words, at: None },
        };
        interpreter::Function {
            pieces: function.pieces.iter().map(piece).collect(),
            references: function.references.iter().map(refers).collect(),
        }
    }
}

fn open(library: &str) -> Result<*mut c_void, Refused> {
    let missing = || Refused::Missing(library.to_owned());
    let name = CString::new(library).map_err(|_| missing())?;
    // SAFETY: the name is a C string, of a library that the new version of the program would load as well.
    let library = unsafe { dlopen(name.as_ptr(), NOW) };
    (!library.is_null()).then_some(library).ok_or_else(missing)
}

fn find(one: &OfSystem, places: &[*mut c_void]) -> Result<u64, Refused> {
    let missing = || Refused::Missing(one.name.clone());
    let name = CString::new(one.name.as_str()).map_err(|_| missing())?;
    let found = places.iter().find_map(|place| {
        // SAFETY: the name is a C string, and the loader of the system only looks for it.
        let found = unsafe { dlsym(*place, name.as_ptr()) };
        (!found.is_null()).then_some(found as u64)
    });
    let found = found.or(one.may_be_missing.then_some(0));
    found.ok_or_else(missing)
}

fn room_for(data: &Data) -> *mut u8 {
    let size = data.size.max(1) as usize;
    let layout = Layout::from_size_align(size, Data::ALIGNMENT as usize).expect("a size that fits");
    // SAFETY: the size is not zero.
    let room = unsafe { alloc_zeroed(layout) };
    if room.is_null() {
        handle_alloc_error(layout);
    }
    room
}
