//! What an app needs to do as the new build with the program that it has: from where it is entered down to all that
//! the program does not have the same.

use std::collections::HashMap;

use super::atoms::{Atom, Atoms, Kind, Target};
use super::compare::{self, Compared};
use super::linked::Linked;
use super::program::{Place, Program};
use super::region::Region;
use super::relocations::Sort;
use super::words::Known;
use super::{Entrances, Impossible, Made};
use crate::{Data, Function, OfSystem, OfThread, Patch, Root, To};

const START_OF_VALUE: u64 = 16;

pub(super) struct Between<'a, 'b> {
    pub(super) before: &'b Atoms<'a>,
    pub(super) after: &'b Atoms<'a>,
    pub(super) compared: &'b Compared,
    pub(super) store: &'b Program<'a>,
    pub(super) now: &'b Program<'a>,
    pub(super) entrances: Entrances<'b>,
}

pub(super) fn pack(between: &Between<'_, '_>) -> Result<Made, Impossible> {
    let mut packer = Packer::new(between);
    let mut roots = Vec::new();
    for name in between.entrances.roots {
        let number = between.after.named.get(name).copied();
        if let Some(number) = number.filter(|number| between.compared.is_changed(*number)) {
            let place = between.store.place_of(name).and_then(Place::single);
            roots.push(Root {
                name: (*name).to_owned(),
                function: packer.number_of(number),
                place: place.unwrap_or_default(),
            });
        }
    }
    packer.follow()?;
    packer.finish(roots)
}

pub(super) struct Packer<'a, 'b> {
    pub(super) between: &'b Between<'a, 'b>,
    pub(super) numbers: HashMap<usize, u32>,
    pub(super) order: Vec<usize>,
    pub(super) functions: Vec<Function>,
    pub(super) data: Region,
    pub(super) of_threads: Region,
    pub(super) values_of_threads: Vec<(u64, u64)>,
    pub(super) apart: Vec<(u64, i32)>,
    pub(super) slots: HashMap<To, u64>,
    pub(super) of_system: Vec<OfSystem>,
    pub(super) linked: Linked<'a>,
    pub(super) known: Known,
}

impl<'a, 'b> Packer<'a, 'b> {
    fn new(between: &'b Between<'a, 'b>) -> Self {
        let linked = Linked::of(between.before, between.store);
        let known = Known::of(between.before, between.store, &linked.functions);
        Self {
            linked,
            known,
            between,
            numbers: HashMap::new(),
            order: Vec::new(),
            functions: Vec::new(),
            data: Region::default(),
            of_threads: Region::default(),
            values_of_threads: Vec::new(),
            apart: Vec::new(),
            slots: HashMap::new(),
            of_system: Vec::new(),
        }
    }

    pub(super) fn atom(&self, number: usize) -> &'b Atom<'a> {
        &self.between.after.all[number]
    }

    pub(super) fn number_of(&mut self, function: usize) -> u32 {
        *self.numbers.entry(function).or_insert_with(|| {
            self.order.push(function);
            self.order.len() as u32 - 1
        })
    }

    fn follow(&mut self) -> Result<(), Impossible> {
        let (mut data, mut of_threads) = (0, 0);
        loop {
            if let Some(number) = self.order.get(self.functions.len()) {
                let function = self.function(*number)?;
                self.functions.push(function);
            } else if let Some(number) = self.data.order.get(data) {
                self.follow_data(*number)?;
                data += 1;
            } else if let Some(number) = self.of_threads.order.get(of_threads) {
                self.follow_start_of_thread(*number)?;
                of_threads += 1;
            } else {
                return Ok(());
            }
        }
    }

    fn follow_data(&mut self, number: usize) -> Result<(), Impossible> {
        let (atom, place) = (self.atom(number), self.data.known_place_of(number));
        if atom.kind == Kind::PlaceOfThread {
            return self.follow_place_of_thread(atom, place);
        }
        for reference in &atom.references {
            let at = place + reference.at;
            match (reference.sort, reference.to) {
                (Sort::Pointer, _) => {
                    let to = self.lead(reference)?;
                    self.data.pointers.push((at, to));
                }
                (Sort::Apart, Target::Atom(other)) if self.atom(other).kind == Kind::Constant => {
                    let to = self.data.place_of(other, self.atom(other))? as i64 + reference.away;
                    self.apart.push((at, (to - place as i64) as i32));
                }
                _ => return Err(Impossible::unknown_way(atom)),
            }
        }
        Ok(())
    }

    // Its first part is a function of the system, and that of the patch takes its place.
    fn follow_place_of_thread(&mut self, atom: &Atom<'a>, place: u64) -> Result<(), Impossible> {
        let mut references = atom.references.iter();
        let start = references.find(|reference| reference.at == START_OF_VALUE);
        let Some(Target::Atom(number)) = start.map(|reference| reference.to) else {
            return Err(Impossible::unknown_way(atom));
        };
        let inside = self.of_threads.place_of(number, self.atom(number))?;
        self.values_of_threads.push((place, inside));
        Ok(())
    }

    fn follow_start_of_thread(&mut self, number: usize) -> Result<(), Impossible> {
        let (atom, place) = (self.atom(number), self.of_threads.known_place_of(number));
        for reference in &atom.references {
            if reference.sort != Sort::Pointer {
                return Err(Impossible::unknown_way(atom));
            }
            let to = self.lead(reference)?;
            self.of_threads.pointers.push((place + reference.at, to));
        }
        Ok(())
    }

    fn finish(self, roots: Vec<Root>) -> Result<Made, Impossible> {
        let Between {
            before,
            after,
            compared,
            store,
            now,
            ..
        } = self.between;
        self.refuse_what_cannot_run(&roots)?;
        let mut data = self.data.content(after);
        for (at, away) in &self.apart {
            let at = *at as usize;
            data[at..at + size_of::<i32>()].copy_from_slice(&away.to_le_bytes());
        }
        let start = self.data.size.next_multiple_of(Data::ALIGNMENT);
        let size = start + self.of_threads.size;
        let mut pointers = self.data.pointers;
        let of_threads = self.of_threads.pointers.iter();
        pointers.extend(of_threads.map(|(at, to)| (start + at, *to)));
        pointers.sort_by_key(|(at, _)| *at);
        if self.of_threads.size > 0 {
            data.resize(start as usize, 0);
            data.extend(self.of_threads.content(after));
        }
        let bytes = data.iter().rposition(|byte| *byte != 0);
        data.truncate(bytes.map_or(0, |last| last + 1));
        let own = |library: &&&[u8]| !store.libraries.contains(library);
        let libraries = now.libraries.iter().filter(own);
        let libraries = libraries.map(|name| String::from_utf8_lossy(name).into_owned());
        let is_another = |number: &&usize| {
            compared.is_changed(**number) && compare::is_another([before, after], **number)
        };
        let told = |number: &usize| after.all[*number].told();
        Ok(Made {
            functions: self.order.iter().map(told).collect(),
            changed: self.order.iter().filter(is_another).map(told).collect(),
            all: after
                .all
                .iter()
                .filter(|atom| atom.kind == Kind::Code)
                .count(),
            proven: 0,
            patch: Patch {
                number: 0,
                needs_a_start: false,
                build: store.build.clone(),
                new_build: now.build.clone(),
                roots,
                functions: self.functions,
                data: Data {
                    bytes: data,
                    size,
                    pointers,
                    of_thread: OfThread {
                        start,
                        size: self.of_threads.size,
                        places: self.values_of_threads,
                    },
                },
                libraries: libraries.collect(),
                of_system: self.of_system,
            },
        })
    }
}
