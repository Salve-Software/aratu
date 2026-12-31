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

    pub(super) fn split_nameless(&mut self) {
        let mut cuts: HashMap<usize, Vec<u64>> = HashMap::new();
        for reference in self.all.iter().flat_map(|atom| &atom.references) {
            if let Target::Atom(number) = reference.to
                && is_nameless(&self.all[number])
                && (1..self.all[number].size as i64).contains(&reference.away)
            {
                cuts.entry(number).or_default().push(reference.away as u64);
            }
        }
        let mut parts: HashMap<usize, Vec<(u64, usize)>> = HashMap::new();
        for (number, mut places) in cuts {
            places.sort_unstable();
            places.dedup();
            let mut starts = vec![(0, number)];
            for place in places.into_iter().rev() {
                let part = self.all[number].split_off(place);
                starts.push((place, self.all.len()));
                self.all.push(part);
            }
            starts.sort_unstable();
            parts.insert(number, starts);
        }
        for reference in self.all.iter_mut().flat_map(|atom| &mut atom.references) {
            if let Target::Atom(number) = reference.to
                && let Some(starts) = parts.get(&number)
            {
                let away = reference.away.max(0) as u64;
                let (place, part) = starts[starts.partition_point(|(place, _)| *place <= away) - 1];
                reference.to = Target::Atom(part);
                reference.away -= place as i64;
            }
        }
    }
}

fn is_nameless(atom: &Atom<'_>) -> bool {
    atom.names.is_empty() && atom.kind == Kind::Constant && atom.references.is_empty()
}

impl Atom<'_> {
    fn split_off(&mut self, at: u64) -> Self {
        let cut = (at as usize).min(self.content.len());
        let rest = match &mut self.content {
            Cow::Borrowed(content) => {
                let (first, rest) = content.split_at(cut);
                *content = first;
                Cow::Borrowed(rest)
            }
            Cow::Owned(content) => Cow::Owned(content.split_off(cut)),
        };
        let part = Self {
            names: Vec::new(),
            content: rest,
            size: self.size - at,
            inside: self.inside + at,
            references: Vec::new(),
            ..*self
        };
        self.size = at;
        part
    }
}
