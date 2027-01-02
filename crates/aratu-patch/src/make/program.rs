//! A program as its linker left it: where its parts are, by their names and by what is in them.

use std::collections::{HashMap, HashSet};

use memchr::memmem;
use object::{
    BinaryFormat, File, Object, ObjectSection, ObjectSegment, ObjectSymbol, SectionKind, SymbolKind,
};

use super::Impossible;

const FIRST_OF_THREAD: u64 = 16;

pub(super) struct Program<'a> {
    pub(super) build: Vec<u8>,
    pub(super) is_apple: bool,
    pub(super) libraries: Vec<&'a [u8]>,
    exports: HashSet<&'a [u8]>,
    imports: HashSet<&'a [u8]>,
    start: u64,
    places: HashMap<&'a str, Place>,
    of_threads: HashMap<&'a str, u64>,
    sections: Vec<Section<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    At(u64),
    Many,
}

impl Place {
    pub(super) fn single(self) -> Option<u64> {
        match self {
            Self::At(place) => Some(place),
            Self::Many => None,
        }
    }
}

struct Section<'a> {
    name: String,
    start: u64,
    content: &'a [u8],
    is_constant: bool,
}

pub(super) struct Bound {
    pub(super) place: u64,
    pub(super) size: u64,
}

impl<'a> Program<'a> {
    pub(super) fn read(bytes: &'a [u8]) -> Result<Self, Impossible> {
        let file = File::parse(bytes)?;
        let is_apple = file.format() == BinaryFormat::MachO;
        let build = match file.mach_uuid()? {
            Some(build) => Some(build.to_vec()),
            None => file.build_id()?.map(<[u8]>::to_vec),
        };
        let start = file
            .segments()
            .filter(|segment| !is_apple || segment.name().is_ok_and(|name| name == Some("__TEXT")))
            .map(|segment| segment.address())
            .min();
        let given = file.dynamic_symbols().filter(ObjectSymbol::is_definition);
        let taken = file.symbols().chain(file.dynamic_symbols());
        let taken = taken.filter(ObjectSymbol::is_undefined);
        let mut this = Self {
            build: build
                .ok_or_else(|| Impossible("the program has no number of its build".into()))?,
            is_apple,
            libraries: file
                .import_libraries()?
                .map(|library| Ok::<_, object::Error>(library?.name()))
                .collect::<Result<_, _>>()?,
            exports: given
                .filter_map(|symbol| symbol.name_bytes().ok())
                .collect(),
            imports: taken
                .filter_map(|symbol| symbol.name_bytes().ok())
                .collect(),
            start: start.unwrap_or_default(),
            places: HashMap::new(),
            of_threads: HashMap::new(),
            sections: Vec::new(),
        };
        let alignment_of_threads = file
            .sections()
            .filter(|section| {
                section.kind() == SectionKind::Tls
                    || section.kind() == SectionKind::UninitializedTls
            })
            .map(|section| section.align())
            .max();
        let before_threads = FIRST_OF_THREAD.max(alignment_of_threads.unwrap_or_default());
        for symbol in file.symbols() {
            let name = symbol.name()?;
            if symbol.kind() == SymbolKind::Tls && !is_apple {
                this.of_threads
                    .insert(name, before_threads + symbol.address());
            } else if !name.starts_with('$') && symbol.section_index().is_some() {
                this.add(name, symbol.address().wrapping_sub(this.start));
            }
        }
        for section in file.sections() {
            let is_constant = matches!(
                section.kind(),
                SectionKind::ReadOnlyData | SectionKind::ReadOnlyString
            );
            let content = section.data().unwrap_or_default();
            if !content.is_empty() && section.address() >= this.start {
                let name = section.name()?;
                let segment = section.segment_name()?;
                this.sections.push(Section {
                    name: segment.map_or(name.into(), |segment| format!("{segment}${name}")),
                    start: section.address() - this.start,
                    content,
                    is_constant,
                });
            }
        }
        Ok(this)
    }

    fn add(&mut self, name: &'a str, at: u64) {
        let place = self.places.entry(name).or_insert(Place::At(at));
        if *place != Place::At(at) {
            *place = Place::Many;
        }
    }

    pub(super) fn place_of(&self, name: &str) -> Option<Place> {
        self.places.get(name).copied()
    }

    pub(super) fn place_of_thread(&self, name: &str) -> Option<u64> {
        self.of_threads.get(name).copied()
    }

    pub(super) fn exports(&self) -> Vec<String> {
        let names = self
            .exports
            .iter()
            .map(|name| String::from_utf8_lossy(name));
        let mut names: Vec<String> = names.map(Into::into).collect();
        names.sort();
        names
    }

    pub(super) fn gives(&self, name: &str) -> bool {
        self.exports.contains(name.as_bytes())
    }

    pub(super) fn takes(&self, name: &str) -> bool {
        self.imports.contains(name.as_bytes())
    }

    pub(super) fn bound(&self, name: &str) -> Option<Bound> {
        const FIRST: [&str; 2] = ["__start_", "section$start$"];
        const END: [&str; 2] = ["__stop_", "section$end$"];
        let of = |starts: [&str; 2]| starts.iter().find_map(|start| name.strip_prefix(start));
        let (first, end) = (of(FIRST), of(END));
        let mut sections = self.sections.iter();
        let section = sections.find(|section| Some(&*section.name) == first.or(end))?;
        let size = section.content.len() as u64;
        Some(Bound {
            place: section.start + if end.is_some() { size } else { 0 },
            size,
        })
    }

    pub(super) fn bytes(&self, at: u64, length: usize) -> Option<&'a [u8]> {
        self.sections.iter().find_map(|section| {
            let first = at.checked_sub(section.start)? as usize;
            section.content.get(first..first.checked_add(length)?)
        })
    }

    pub(super) fn word(&self, at: u64) -> Option<u32> {
        let bytes = self.bytes(at, size_of::<u32>())?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    pub(super) fn has(&self, at: u64, content: &[u8], but: &[u64]) -> bool {
        let there = self.bytes(at, content.len());
        there.is_some_and(|there| {
            let is_pointer = |at: usize| {
                but.iter()
                    .any(|from| (*from..*from + 8).contains(&(at as u64)))
            };
            let pairs = there.iter().zip(content).enumerate();
            { pairs }.all(|(at, (own, other))| own == other || is_pointer(at))
        })
    }

    pub(super) fn find(&self, content: &[u8], alignment: u64) -> Option<u64> {
        if content.is_empty() {
            return None;
        }
        let finder = memmem::Finder::new(content);
        let constants = self.sections.iter().filter(|section| section.is_constant);
        constants
            .flat_map(|section| {
                let places = finder.find_iter(section.content);
                places.map(|at| section.start + at as u64)
            })
            .find(|at| (at + self.start).is_multiple_of(alignment))
    }
}
