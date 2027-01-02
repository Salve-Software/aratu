//! The functions and the data of a build, each with what it refers to.

use std::borrow::Cow;
use std::collections::HashMap;

use super::relocations::Sort;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Code,
    Constant,
    Variable,
    PlaceOfThread,
    StartOfThread,
}

pub(super) struct Atom<'a> {
    pub(super) names: Vec<&'a str>,
    pub(super) kind: Kind,
    pub(super) section: &'a str,
    pub(super) is_for_system: bool,
    pub(super) has_tables: bool,
    pub(super) content: Cow<'a, [u8]>,
    pub(super) size: u64,
    pub(super) alignment: u64,
    pub(super) inside: u64,
    pub(super) references: Vec<Reference<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Reference<'a> {
    pub(super) at: u64,
    pub(super) sort: Sort,
    pub(super) to: Target<'a>,
    pub(super) away: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target<'a> {
    Atom(usize),
    Name { name: &'a str, is_weak: bool },
}

#[derive(Default)]
pub(super) struct Atoms<'a> {
    pub(super) all: Vec<Atom<'a>>,
    pub(super) named: HashMap<&'a str, usize>,
}

impl<'a> Atom<'a> {
    pub(super) fn name(&self) -> Option<&'a str> {
        let names = self.names.iter().copied();
        names.filter(|name| !is_only_counted(name)).min()
    }

    pub(super) fn own_alignment(&self) -> u64 {
        1 << (self.inside | self.alignment).trailing_zeros()
    }

    // A compiler cuts what many functions have in common out of them. It is no function: it takes its registers and its
    // stack from wherever it is called, and nobody else can call it.
    pub(super) fn is_cut_out(&self) -> bool {
        let is_one = |name: &&str| name.trim_start_matches('_').starts_with(CUT_OUT);
        self.names.iter().any(is_one)
    }

    // Most functions can panic, and so lead to what the standard library does then. The app ends there in any case, so
    // that of the store does for all of them.
    pub(super) fn end_of_app(&self) -> Option<&'static str> {
        const ENDS: [&str; 2] = ["rust_begin_unwind", "__rust_alloc_error_handler"];
        let of_compiler = self.names.iter().filter(|name| name.contains("__rustc"));
        let mut of_compiler = of_compiler.filter(|_| self.kind == Kind::Code);
        of_compiler.find_map(|name| ENDS.into_iter().find(|end| name.ends_with(end)))
    }

    pub(super) fn told(&self) -> String {
        let name = self.name().or(self.names.first().copied());
        name.map_or_else(|| format!("a part of {}", self.section), ToOwned::to_owned)
    }
}

const CUT_OUT: &str = "OUTLINED_FUNCTION_";

fn is_only_counted(name: &str) -> bool {
    const COUNTED: [&str; 7] = [
        CUT_OUT,
        "MergedGlobals",
        "alloc_",
        "anon.",
        "switch.table.",
        "vtable.",
        "unnamed_",
    ];
    let name = name.trim_start_matches('_');
    COUNTED.iter().any(|counted| name.starts_with(counted))
}

impl Atoms<'_> {
    pub(super) fn find_names(&mut self) {
        let references = self.all.iter_mut().flat_map(|atom| &mut atom.references);
        for reference in references {
            if let Target::Name { name, .. } = reference.to
                && let Some(number) = self.named.get(name)
            {
                reference.to = Target::Atom(*number);
            }
        }
    }
}
