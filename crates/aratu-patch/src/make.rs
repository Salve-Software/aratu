//! Finds what changed between two builds of an app, and makes a patch of it.

#[cfg(feature = "of-all")]
mod all;
mod atoms;
mod check;
mod code;
mod compare;
mod crates;
mod lead;
mod linked;
mod objects;
mod pack;
mod placed;
mod program;
mod proof;
mod reach;
mod region;
mod relocations;
mod tables;
mod words;

use std::fmt;

use crate::Patch;
use atoms::Atom;

/// What LLVM has to be told for both builds. It would put parts of many functions and variables into one, and a small
/// change would then be one of all of them.
pub const FOR_LLVM: [&str; 2] = [
    "-aarch64-enable-global-merge=false",
    "-enable-machine-outliner=never",
];

/// A build of an app: what its linker got, which are object files and archives of them, and what it made of them,
/// with the names of its functions.
#[derive(Clone, Debug, Default)]
pub struct Build<'a> {
    pub objects: Vec<&'a [u8]>,
    pub program: &'a [u8],
}

/// Where an app is entered: by the functions that a patch can take the place of, and by those that stay as they are
/// although they lead there, as the one that loads the patch.
#[derive(Clone, Copy, Debug, Default)]
pub struct Entrances<'a> {
    pub roots: &'a [&'a str],
    pub stay: &'a [&'a str],
    /// The variables by which the program tells something to the patch. The new build has to have the same.
    pub shared: &'a [&'a str],
    /// The crates of the app itself. One that is open has used their variables, and the new build may understand what is
    /// in them in another way, so they have to begin anew for it.
    pub own: &'a [&'a str],
    /// Whether a patch that an open app can take is worth more functions.
    pub is_for_open_apps: bool,
}

/// A patch, and the names of the functions in it by their numbers.
#[derive(Clone, Debug)]
pub struct Made {
    pub patch: Patch,
    pub functions: Vec<String>,
    /// Those that changed themselves. The others only lead to them.
    pub changed: Vec<String>,
    /// How many functions the app has.
    pub all: usize,
    /// How many parts of the new build were looked at beside those that an app with the patch has.
    pub proven: usize,
}

/// Why there is no patch for what changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Impossible(pub String);

impl fmt::Display for Impossible {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for Impossible {}

impl Impossible {
    fn too_much(count: usize) -> Self {
        Self(format!("too much changed for a patch: {count} functions"))
    }

    fn unknown_way(atom: &Atom<'_>) -> Self {
        let told = atom.told();
        Self(format!(
            "{told} refers to something in a way that is not known"
        ))
    }

    fn named_twice(name: &str) -> Self {
        Self(format!("the app has two parts named {name}"))
    }
}

impl From<object::Error> for Impossible {
    fn from(error: object::Error) -> Self {
        Self(format!("a file of the build cannot be read: {error}"))
    }
}

/// The number that a linker gave a program.
pub fn number_of(program: &[u8]) -> Result<Vec<u8>, Impossible> {
    Ok(program::Program::read(program)?.build)
}

/// The names of the functions of a library that others can call.
pub fn exports_of(program: &[u8]) -> Result<Vec<String>, Impossible> {
    Ok(program::Program::read(program)?.exports())
}

/// Finds what `now` has that differs from the build that is in the store. A patch without functions says that nothing
/// of what the app does changed. One that would do something else than `now` is never given back.
pub fn make(
    store: &Build<'_>,
    now: &Build<'_>,
    entrances: Entrances<'_>,
) -> Result<Made, Impossible> {
    look_between(store, now, entrances, |between| {
        let mut made = made_of(between)?;
        if !between.after.have_names_with_crates(entrances.own) {
            made.patch.needs_a_start = true;
            return Ok(made);
        }
        if !made.patch.needs_a_start {
            return Ok(made);
        }
        let compared = compare::compare([between.before, between.after], entrances.own);
        let anew = made_of(&pack::Between {
            compared: &compared,
            ..*between
        });
        let is_worth_it = |anew: &Made| {
            let is_as_small = anew.functions.len() <= made.functions.len();
            !anew.patch.needs_a_start && (is_as_small || entrances.is_for_open_apps)
        };
        Ok(anew.ok().filter(is_worth_it).unwrap_or(made))
    })
}

fn made_of(between: &pack::Between<'_, '_>) -> Result<Made, Impossible> {
    between.refuse_other_entrances()?;
    between.refuse_what_nobody_leads_to()?;
    let mut made = pack::pack(between)?;
    let proven = proof::prove(between, &made.patch)?;
    made.proven = proven.parts;
    made.patch.needs_a_start = proven.needs_a_start && !made.patch.roots.is_empty();
    Ok(made)
}

fn look_between<R>(
    store: &Build<'_>,
    now: &Build<'_>,
    entrances: Entrances<'_>,
    find: impl FnOnce(&pack::Between<'_, '_>) -> Result<R, Impossible>,
) -> Result<R, Impossible> {
    let before = objects::read(&store.objects)?;
    let after = objects::read(&now.objects)?;
    find(&pack::Between {
        before: &before,
        after: &after,
        compared: &compare::compare([&before, &after], &[]),
        store: &program::Program::read(store.program)?,
        now: &program::Program::read(now.program)?,
        entrances,
    })
}

#[cfg(test)]
pub(crate) fn with_proofs(
    store: &Build<'_>,
    now: &Build<'_>,
    entrances: Entrances<'_>,
    find: impl FnOnce(&dyn Fn(&Patch) -> Result<usize, Impossible>),
) {
    let done = look_between(store, now, entrances, |between| {
        find(&|patch| Ok(proof::prove(between, patch)?.parts));
        Ok(())
    });
    done.expect("two builds");
}

/// Makes a patch of a program that has all of its functions, to try the interpreter with them.
#[cfg(feature = "of-all")]
#[doc(hidden)]
pub fn make_of_all(build: &Build<'_>, entrances: Entrances<'_>) -> Result<Made, Impossible> {
    let atoms = objects::read(&build.objects)?;
    let program = program::Program::read(build.program)?;
    pack::pack(&pack::Between {
        before: &atoms,
        after: &atoms,
        compared: &compare::Compared::with_all_changed(&atoms, program.is_apple),
        store: &program,
        now: &program,
        entrances,
    })
}
