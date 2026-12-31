//! What an app needs to do as the new build with the program that it has: from where it is entered down to all that
//! the program does not have the same.

use std::collections::{HashMap, HashSet};

use aratu_interpreter::{self as interpreter, Program as Interpreted, Refused};

use super::atoms::{Atom, Atoms, Kind, Reference, Target};
use super::compare::{self, Compared};
use super::program::{Place, Program};
use super::region::Region;
use super::relocations::Sort;
use super::{Entrances, Impossible, Made};
use crate::{Data, Function, OfSystem, OfThread, Patch, Root, To, Way, Words};

const POINTER: u64 = 8;
const INSTRUCTION: u64 = 4;
const HEADER_ON_APPLE: &str = "___dso_handle";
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
    between.refuse_other_entrances()?;
    between.refuse_what_nobody_leads_to()?;
    let mut packer = Packer::new(between);
    let mut roots = Vec::new();
    for name in between.entrances.roots {
        let number = between.after.named.get(name).copied();
        if let Some(number) = number.filter(|number| between.compared.is_changed(*number)) {
            roots.push(Root {
                name: (*name).to_owned(),
                function: packer.number_of(number),
            });
        }
    }
    packer.follow()?;
    packer.finish(roots)
}

impl Between<'_, '_> {
    fn refuse_other_entrances(&self) -> Result<(), Impossible> {
        let Entrances { roots, stay } = self.entrances;
        let is_known = |name: &&str| roots.contains(name) || stay.contains(name);
        let atoms = self.after.all.iter().enumerate();
        for (_, atom) in atoms.filter(|(number, _)| self.compared.is_changed(*number)) {
            if atom.is_for_system {
                return Err(Impossible(format!(
                    "{} changed, or what it leads to, and the system reads it before the app begins",
                    atom.told()
                )));
            }
            let given = atom.names.iter().find(|name| self.now.gives(name));
            if let Some(name) = given.filter(|_| !atom.names.iter().any(is_known)) {
                return Err(Impossible(format!(
                    "{name} changed, or what it leads to, and it is called from outside of the app"
                )));
            }
        }
        Ok(())
    }
}

// These come back twice, or take what they work on from a register of whoever calls them.
fn is_called_in_its_own_way(name: &str) -> bool {
    const JUMPS: [&str; 7] = [
        "setjmp",
        "sigsetjmp",
        "longjmp",
        "siglongjmp",
        "getcontext",
        "setcontext",
        "swapcontext",
    ];
    const OF_A_REGISTER: [&str; 2] = ["objc_retain_x", "objc_release_x"];
    let is_a_jump = JUMPS.contains(&name.trim_start_matches('_'));
    is_a_jump || OF_A_REGISTER.iter().any(|start| name.starts_with(start))
}

struct Packer<'a, 'b> {
    between: &'b Between<'a, 'b>,
    numbers: HashMap<usize, u32>,
    order: Vec<usize>,
    functions: Vec<Function>,
    data: Region,
    of_threads: Region,
    values_of_threads: Vec<(u64, u64)>,
    apart: Vec<(u64, i32)>,
    slots: HashMap<To, u64>,
    of_system: Vec<OfSystem>,
}

impl<'a, 'b> Packer<'a, 'b> {
    fn new(between: &'b Between<'a, 'b>) -> Self {
        Self {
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

    fn atom(&self, number: usize) -> &'b Atom<'a> {
        &self.between.after.all[number]
    }

    fn number_of(&mut self, function: usize) -> u32 {
        *self.numbers.entry(function).or_insert_with(|| {
            self.order.push(function);
            self.order.len() as u32 - 1
        })
    }

    fn follow(&mut self) -> Result<(), Impossible> {
        let (mut data, mut of_threads) = (0, 0);
        loop {
            if let Some(number) = self.order.get(self.functions.len()) {
                let function = self.function(self.atom(*number))?;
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

    fn function(&mut self, atom: &'b Atom<'a>) -> Result<Function, Impossible> {
        let words = atom.content.as_chunks().0.iter().copied();
        let mut words: Vec<u32> = words.map(u32::from_le_bytes).collect();
        let mut references = Vec::with_capacity(atom.references.len());
        for reference in &atom.references {
            let word = reference.at / INSTRUCTION;
            let (way, to) = match reference.sort {
                Sort::Whole => (Way::Whole, self.lead(reference)?),
                Sort::Page => (Way::Page, self.lead(reference)?),
                Sort::InPage => (Way::InPage, self.lead(reference)?),
                Sort::PageOfPlace => (Way::Page, self.place_with(reference)?),
                Sort::InPageOfPlace => (Way::InPage, self.place_with(reference)?),
                Sort::OfThread(part) => {
                    let away = self.distance_in_thread(reference)?;
                    let word = &mut words[word as usize];
                    *word = part.written_into(*word, away);
                    continue;
                }
                Sort::Pointer | Sort::Apart | Sort::Unknown => return Err(unknown_way(atom)),
            };
            let word = word as u32;
            references.push(crate::Reference { word, way, to });
        }
        references.sort_by_key(|reference| reference.word);
        let words = self.words_of_program(atom).unwrap_or(Words::Own(words));
        Ok(Function { words, references })
    }

    // Most functions of a patch are as they were, and only lead to others. The linker may have written some of their
    // instructions another way.
    fn words_of_program(&self, atom: &Atom<'_>) -> Option<Words> {
        let Between { before, store, .. } = self.between;
        let name = atom.name()?;
        let old = &before.all[*before.named.get(name)?];
        let start = store.place_of(name)?.single()?;
        let own = &*atom.content;
        let there = store.bytes(start, own.len())?;
        let mut references = atom.references.iter().peekable();
        let is_same = |(at, (own, there)): (usize, (&[u8; 4], &[u8; 4]))| {
            let of_word = |reference: &&Reference<'_>| reference.at == at as u64 * INSTRUCTION;
            let reference = references.next_if(|reference| of_word(reference));
            let kept = reference.map_or(u32::MAX, |reference| reference.sort.kept_by_linker());
            let [own, there] = [own, there].map(|word| u32::from_le_bytes(*word) & kept);
            own == there
        };
        let words = own.as_chunks().0.iter().zip(there.as_chunks().0);
        let is_there = old.content == atom.content && words.enumerate().all(is_same);
        is_there.then_some(Words::OfProgram {
            start,
            count: (own.len() / 4) as u32,
        })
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
                _ => return Err(unknown_way(atom)),
            }
        }
        Ok(())
    }

    // Its first part is a function of the system, and that of the patch takes its place.
    fn follow_place_of_thread(&mut self, atom: &Atom<'a>, place: u64) -> Result<(), Impossible> {
        let mut references = atom.references.iter();
        let start = references.find(|reference| reference.at == START_OF_VALUE);
        let Some(Target::Atom(number)) = start.map(|reference| reference.to) else {
            return Err(unknown_way(atom));
        };
        let inside = self.of_threads.place_of(number, self.atom(number))?;
        self.values_of_threads.push((place, inside));
        Ok(())
    }

    fn follow_start_of_thread(&mut self, number: usize) -> Result<(), Impossible> {
        let (atom, place) = (self.atom(number), self.of_threads.known_place_of(number));
        for reference in &atom.references {
            if reference.sort != Sort::Pointer {
                return Err(unknown_way(atom));
            }
            let to = self.lead(reference)?;
            self.of_threads.pointers.push((place + reference.at, to));
        }
        Ok(())
    }

    fn lead(&mut self, reference: &Reference<'a>) -> Result<To, Impossible> {
        let away = reference.away;
        let number = match reference.to {
            Target::Atom(number) => number,
            Target::Name { name, is_weak } => return self.outside(name, is_weak, away),
        };
        let atom = self.atom(number);
        if let Some(place) = self.place_in_store(number)? {
            return Ok(To::Program(place.wrapping_add_signed(away)));
        }
        if atom.kind == Kind::Code {
            let function = To::Function(self.number_of(number));
            return (away == 0)
                .then_some(function)
                .ok_or_else(|| unknown_way(atom));
        }
        let place = self.data.place_of(number, atom)?;
        let place = place.checked_add_signed(away).map(To::Data);
        place.ok_or_else(|| unknown_way(atom))
    }

    fn outside(&mut self, name: &str, may_be_missing: bool, away: i64) -> Result<To, Impossible> {
        let Between { store, now, .. } = self.between;
        if name == HEADER_ON_APPLE {
            return Ok(To::Program(away as u64));
        }
        if let (Some(bound), Some(new)) = (store.bound(name), now.bound(name)) {
            let place = To::Program(bound.place.wrapping_add_signed(away));
            let is_same = bound.size == new.size;
            return is_same.then_some(place).ok_or_else(|| {
                Impossible(format!("the linker has collected other parts for {name}"))
            });
        }
        match store.place_of(name) {
            Some(Place::At(place)) => return Ok(To::Program(place.wrapping_add_signed(away))),
            Some(Place::Many) => return Err(named_twice(name)),
            None => {}
        }
        if name.is_empty() || away != 0 || now.place_of(name).is_some() {
            return Err(Impossible(format!(
                "{name} is of a library that the app in the store does not have"
            )));
        }
        let own = name.strip_prefix('_').filter(|_| store.is_apple);
        let own = own.unwrap_or(name);
        if !now.takes(name) || is_called_in_its_own_way(own) {
            return Err(Impossible(format!(
                "{name} is called, which only code of the processor can do"
            )));
        }
        let one = OfSystem {
            name: own.to_owned(),
            may_be_missing,
        };
        let known = self.of_system.iter().position(|other| *other == one);
        let number = known.unwrap_or_else(|| {
            self.of_system.push(one);
            self.of_system.len() - 1
        });
        Ok(To::System(number as u32))
    }

    // Any copy of a constant without a name is as good, so it is looked for by what is in it.
    fn place_in_store(&self, number: usize) -> Result<Option<u64>, Impossible> {
        let Between {
            before,
            compared,
            store,
            ..
        } = self.between;
        let atom = self.atom(number);
        let twins = compared.twins[number].iter().map(|twin| &before.all[*twin]);
        let names = twins.flat_map(|twin| &twin.names);
        let mut places = names.filter_map(|name| Some((*name, store.place_of(name)?)));
        match atom.kind {
            Kind::Code if atom.is_cut_out() => Ok(None),
            Kind::Code => Ok(places.find_map(|(_, place)| place.single())),
            Kind::Constant => {
                let pointers: Vec<u64> = atom.references.iter().map(|one| one.at).collect();
                let has_it = |place: &u64| store.has(*place, &atom.content, &pointers);
                let mut places = places.filter_map(|(_, place)| place.single());
                let is_any_as_good = pointers.is_empty() && !atom.is_one_of_its_own();
                let find = || store.find(&atom.content, atom.own_alignment());
                let place = places.find(has_it);
                Ok(place.or_else(|| is_any_as_good.then(find)?))
            }
            _ => match places.next() {
                Some((name, Place::Many)) => Err(named_twice(name)),
                Some((_, Place::At(place))) => Ok(Some(place)),
                None => Ok(None),
            },
        }
    }

    fn place_with(&mut self, reference: &Reference<'a>) -> Result<To, Impossible> {
        let to = self.lead(reference)?;
        if let Some(place) = self.slots.get(&to) {
            return Ok(To::Data(*place));
        }
        let place = self.data.room_for(POINTER, POINTER);
        self.data.pointers.push((place, to));
        self.slots.insert(to, place);
        Ok(To::Data(place))
    }

    fn distance_in_thread(&self, reference: &Reference<'a>) -> Result<u64, Impossible> {
        let Target::Atom(number) = reference.to else {
            return Err(Impossible(
                "a value of a thread is of another library".into(),
            ));
        };
        let twins = self.between.compared.twins[number].iter();
        let mut names = twins.flat_map(|twin| &self.between.before.all[*twin].names);
        let place = names.find_map(|name| self.between.store.place_of_thread(name));
        let place = place.ok_or_else(|| {
            let told = self.atom(number).told();
            Impossible(format!(
                "{told} is a new value of each thread, which Linux has no place for"
            ))
        })?;
        Ok(place.wrapping_add_signed(reference.away))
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
            patch: Patch {
                number: 0,
                build: store.build.clone(),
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

    fn refuse_what_cannot_run(&self, roots: &[Root]) -> Result<(), Impossible> {
        let checked = Checked::new(self.between.store, &self.functions);
        if let Err(refused) = Interpreted::check(&checked) {
            let (Refused::Instruction { function, word } | Refused::Reference { function, word }) =
                refused
            else {
                return Err(too_much(self.functions.len()));
            };
            let told = self.atom(self.order[function]).told();
            let instruction = checked.words[function].get(word).copied();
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
            return Err(too_much(self.functions.len()));
        }
        Ok(())
    }
}

// The functions of a patch as an app will read them, but for the addresses.
struct Checked<'a> {
    functions: &'a [Function],
    words: Vec<Vec<u32>>,
}

impl<'a> Checked<'a> {
    fn new(store: &Program<'_>, functions: &'a [Function]) -> Self {
        let words = functions.iter().map(|function| match &function.words {
            Words::Own(words) => words.clone(),
            Words::OfProgram { start, count } => {
                let bytes = store.bytes(*start, *count as usize * 4);
                let words = bytes.unwrap_or_default().as_chunks().0.iter().copied();
                words.map(u32::from_le_bytes).collect()
            }
        });
        Self {
            functions,
            words: words.collect(),
        }
    }
}

impl interpreter::Functions for Checked<'_> {
    fn count(&self) -> usize {
        self.functions.len()
    }

    fn read(&self, number: usize) -> interpreter::Function<'_> {
        let refers = |reference: &crate::Reference| interpreter::Reference {
            word: reference.word,
            way: reference.way,
            to: match reference.to {
                To::Function(number) => interpreter::Place::Function(number),
                To::Program(_) | To::Data(_) | To::System(_) => interpreter::Place::Address(0),
            },
        };
        interpreter::Function {
            words: &self.words[number],
            references: self.functions[number]
                .references
                .iter()
                .map(refers)
                .collect(),
        }
    }
}

fn too_much(count: usize) -> Impossible {
    Impossible(format!("too much changed for a patch: {count} functions"))
}

fn unknown_way(atom: &Atom<'_>) -> Impossible {
    let told = atom.told();
    Impossible(format!(
        "{told} refers to something in a way that is not known"
    ))
}

fn named_twice(name: &str) -> Impossible {
    Impossible(format!("the app has two parts named {name}"))
}
