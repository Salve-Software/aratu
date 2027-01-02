//! Whether an app does with a patch what the new build does. From where an app is entered on, each part that it comes to
//! is looked at beside that of the new build, and so is all that this one leads to.

mod needed;
mod written;

use std::collections::{BTreeSet, HashMap, HashSet};

use super::Impossible;
use super::atoms::{Atom, Kind, Reference, Target};
use super::lead::HEADER_ON_APPLE;
use super::linked::Linked;
use super::pack::Between;
use super::placed::{Placed, jump, told_at};
use super::program::Place;
use super::relocations::Sort;
use crate::{Data, Patch, To, Way};
use written::Written;

const INSTRUCTION: u64 = 4;
const START_OF_VALUE: u64 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Here {
    Function(u32),
    Data(u64),
    Store(usize),
}

#[derive(Clone, Copy, Debug)]
enum Leads {
    To(Here, usize),
    OutOfTheApp,
    ToAnyWithTheSame,
}

struct Proof<'a, 'b> {
    between: &'b Between<'a, 'b>,
    patch: &'b Patch,
    store: Placed<'a, 'b>,
    now: Placed<'a, 'b>,
    linked: Linked<'a>,
    in_data: HashMap<usize, u64>,
    kept_addresses: BTreeSet<u64>,
    count_of_pointers: usize,
    known: HashSet<(Here, usize)>,
    left: Vec<(Here, usize)>,
    needs_a_start: bool,
}

pub(super) struct Proven {
    pub(super) parts: usize,
    pub(super) needs_a_start: bool,
}

pub(super) fn prove(between: &Between<'_, '_>, patch: &Patch) -> Result<Proven, Impossible> {
    let mut proof = Proof {
        between,
        patch,
        store: Placed::new(between.before, between.store),
        now: Placed::new(between.after, between.now),
        linked: Linked::of(between.before, between.store),
        in_data: HashMap::new(),
        kept_addresses: BTreeSet::new(),
        count_of_pointers: 0,
        known: HashSet::new(),
        left: Vec::new(),
        needs_a_start: false,
    };
    proof.enter()?;
    while let Some((here, there)) = proof.left.pop() {
        let done = match here {
            Here::Function(number) => proof.function(number, there),
            Here::Data(place) => proof.data(place, there),
            Here::Store(number) => proof.part_of_store(number, there),
        };
        done.map_err(|told| {
            let name = proof.now.atom(there).told();
            Impossible(format!(
                "the patch would not do as the new build: in {name}, {told}"
            ))
        })?;
    }
    let is_exact = proof.has_only_what_is_needed();
    is_exact.map_err(|told| Impossible(format!("the patch is not right: {told}")))?;
    Ok(Proven {
        parts: proof.known.len(),
        needs_a_start: proof.needs_a_start,
    })
}

impl<'a> Proof<'a, '_> {
    fn enter(&mut self) -> Result<(), Impossible> {
        let Between {
            before,
            after,
            entrances,
            compared,
            ..
        } = self.between;
        let roots = &self.patch.roots;
        let missing = |name: &str| Impossible(format!("the store has no {name}"));
        for (name, there) in entrances.roots.iter().filter_map(|name| {
            let there = after.named.get(name);
            there.map(|there| (*name, *there))
        }) {
            let of_patch = roots.iter().find(|root| root.name == name);
            let of_store = before.named.get(name).map(|number| Here::Store(*number));
            let place = self.between.store.place_of(name).and_then(Place::single);
            if of_patch.is_some_and(|root| root.place != place.unwrap_or_default()) {
                return Err(Impossible(format!("the store has {name} at another place")));
            }
            let here = of_patch.map_or(of_store, |root| Some(Here::Function(root.function)));
            self.follow(Leads::To(here.ok_or_else(|| missing(name))?, there));
        }
        for (number, atom) in after.all.iter().enumerate() {
            if atom.is_for_system && self.now.has_what_it_leads_to(number) {
                let twin = compared.twins[number].first();
                let twin = twin.ok_or_else(|| missing(&atom.told()))?;
                self.follow(Leads::To(Here::Store(*twin), number));
            }
        }
        Ok(())
    }

    fn follow(&mut self, leads: Leads) {
        if let Leads::To(here, there) = leads
            && self.known.insert((here, there))
        {
            self.left.push((here, there));
        }
    }

    fn function(&mut self, number: u32, there: usize) -> Result<(), String> {
        let atom = self.now.atom(there);
        let is_as_told = self.now.is_as_told(there);
        is_as_told.map_err(|told| format!("{told} in the new build"))?;
        let function = self.patch.functions.get(number as usize);
        let function = function.filter(|function| self.now.place_of(there) == Some(function.place));
        let written = Written::of(function.ok_or("it is another function")?, &self.store);
        if written.words.len() as u64 * INSTRUCTION != atom.content.len() as u64 {
            return Err("it has another length".into());
        }
        self.instructions(number, atom, &written)?;
        for group in atom.groups_with_one_address() {
            let first = group[0];
            if matches!(first.sort, Sort::OfThread(_)) {
                continue;
            }
            let candidates = written.where_all_lead(&group)?;
            let right = candidates.iter().find_map(|to| self.leads(*to, first));
            let right = right.ok_or_else(|| {
                let told = format!("leads to {candidates:x?}, and not to {}", self.told(first));
                told_at(first.at, &told)
            })?;
            self.follow(right);
        }
        Ok(())
    }

    fn instructions(
        &mut self,
        number: u32,
        atom: &Atom<'a>,
        written: &Written<'_>,
    ) -> Result<(), String> {
        let itself = Some((Way::Whole, To::Function(number)));
        let (mut references, mut used) = (atom.references.iter().peekable(), 0);
        for (at, own) in atom.words() {
            let reference = references.next_if(|reference| reference.at == at);
            let (word, place) = written.words[(at / INSTRUCTION) as usize];
            let leads = written.leads(at);
            used += usize::from(leads.is_some());
            let (expected, free) = match reference {
                Some(Reference {
                    sort: Sort::OfThread(part),
                    to: Target::Atom(value),
                    away,
                    ..
                }) => (
                    part.written_into(own, self.value_of_thread(*value, *away)?),
                    0,
                ),
                Some(reference) => (own, !reference.sort.kept_by_linker()),
                None if leads.is_some() && leads == itself && jump(own, at) == Some(0) => {
                    (own, !Sort::Whole.kept_by_linker())
                }
                None => (own, 0),
            };
            let way = reference.map_or(leads.filter(|leads| Some(*leads) == itself), |reference| {
                leads.filter(|(way, _)| Some(*way) == reference.sort.way())
            });
            let free = if place.is_some() { free } else { 0 };
            if way != leads || (word ^ expected) & !free != 0 {
                let told = format!("is {word:08x} and not {expected:08x}, or leads away");
                return Err(told_at(at, &told));
            }
        }
        let is_of_all = used == written.count_of_references();
        is_of_all
            .then_some(())
            .ok_or_else(|| "a reference is of no instruction".into())
    }

    fn value_of_thread(&mut self, value: usize, away: i64) -> Result<u64, String> {
        let twins = self.between.compared.twins[value].iter();
        let mut known = twins.filter_map(|twin| {
            let mut names = self.store.atom(*twin).names.iter();
            let start = names.find_map(|name| self.store.program.place_of_thread(name))?;
            Some((*twin, start))
        });
        let known = known.next();
        let (twin, start) = known.ok_or("a value of a thread is not in the store")?;
        self.follow(Leads::To(Here::Store(twin), value));
        Ok(start.wrapping_add_signed(away))
    }

    fn leads(&mut self, to: To, reference: &Reference<'a>) -> Option<Leads> {
        if let (true, To::Data(place)) = (reference.sort.is_of_place(), to) {
            let is_new = self.kept_addresses.insert(place);
            self.count_of_pointers += usize::from(is_new);
            let pointer = Reference {
                sort: Sort::Pointer,
                ..*reference
            };
            return self.leads(pointer_at(&self.patch.data, place)?, &pointer);
        }
        let (there, away) = match reference.to {
            Target::Atom(there) => (there, -reference.away),
            Target::Name { name, is_weak } => {
                let is_right = match to {
                    To::System(number) => {
                        let one = self.patch.of_system.get(number as usize)?;
                        let is_it = name == one.name || name.strip_prefix('_') == Some(&one.name);
                        is_it && one.may_be_missing == is_weak
                    }
                    To::Program(place) => self.is_way_out(place, name, reference),
                    To::Function(_) | To::Data(_) => false,
                };
                return is_right.then_some(Leads::OutOfTheApp);
            }
        };
        match to {
            To::System(_) => None,
            To::Function(number) => (away == 0).then_some(Leads::To(Here::Function(number), there)),
            To::Data(place) => self.leads_into_data(place.checked_add_signed(away)?, there),
            To::Program(place) => self.leads_into_store(place.wrapping_add_signed(away), there),
        }
    }

    fn is_way_out(&self, place: u64, name: &str, reference: &Reference<'_>) -> bool {
        if reference.sort.is_of_place() {
            return self.linked.slots.get(name) == Some(&place);
        }
        let store = self.between.store;
        let known = [
            store.place_of(name).and_then(Place::single),
            store.bound(name).map(|bound| bound.place),
            (name == HEADER_ON_APPLE).then_some(0),
            self.linked.calls.get(name).copied(),
        ];
        let mut known = known.iter().flatten();
        known.any(|known| known.wrapping_add_signed(reference.away) == place)
    }

    fn leads_into_data(&mut self, start: u64, there: usize) -> Option<Leads> {
        let known = *self.in_data.entry(there).or_insert(start);
        (known == start).then_some(Leads::To(Here::Data(start), there))
    }

    fn leads_into_store(&self, start: u64, there: usize) -> Option<Leads> {
        let mut twins = self.between.compared.twins[there].iter();
        if let Some(twin) = twins.find(|twin| self.store.is_at(**twin, start)) {
            return Some(Leads::To(Here::Store(*twin), there));
        }
        let atom = self.now.atom(there);
        let is_plain = atom.kind == Kind::Constant && atom.references.is_empty();
        let is_any_as_good = is_plain && !atom.is_one_of_its_own();
        let has_it = is_any_as_good && self.store.program.has(start, &atom.content, &[]);
        has_it.then_some(Leads::ToAnyWithTheSame)
    }

    fn data(&mut self, place: u64, there: usize) -> Result<(), String> {
        let (atom, data) = (self.now.atom(there), &self.patch.data);
        if !place.is_multiple_of(atom.own_alignment()) || place + atom.size > data.size {
            return Err("there is no room for it".into());
        }
        let own = data.part(place, atom.size);
        let mut expected = atom.content.to_vec();
        expected.resize(own.len(), 0);
        for reference in &atom.references {
            let at = reference.at as usize;
            let right = match reference.sort {
                _ if atom.kind == Kind::PlaceOfThread => self.start_of_value(place, reference),
                Sort::Pointer => {
                    self.count_of_pointers += 1;
                    let to = pointer_at(data, place + reference.at);
                    to.and_then(|to| self.leads(to, reference))
                }
                Sort::Apart => {
                    let part = own.get(at..).and_then(|rest| rest.first_chunk());
                    let away = i32::from_le_bytes(*part.ok_or("it ends too early")?);
                    expected[at..at + 4].copy_from_slice(&away.to_le_bytes());
                    let to = place.checked_add_signed(away.into());
                    to.and_then(|to| self.leads(To::Data(to), reference))
                }
                _ => None,
            };
            let told = || format!("byte {at} does not lead to {}", self.told(reference));
            let right = right.ok_or_else(told)?;
            self.follow(right);
        }
        (own == expected)
            .then_some(())
            .ok_or_else(|| "it begins with something else".into())
    }

    // The system finds a value of a thread by a function of its own, for which an app with a patch has another one.
    fn start_of_value(&mut self, place: u64, reference: &Reference<'a>) -> Option<Leads> {
        let of_thread = &self.patch.data.of_thread;
        let (_, inside) = of_thread.places.iter().find(|(at, _)| *at == place)?;
        match (reference.at, reference.to) {
            (0, Target::Name { .. }) => Some(Leads::OutOfTheApp),
            (START_OF_VALUE, Target::Atom(there)) => {
                self.leads_into_data(of_thread.start + inside, there)
            }
            _ => None,
        }
    }

    fn part_of_store(&mut self, number: usize, there: usize) -> Result<(), String> {
        let (own, other) = (self.store.atom(number), self.now.atom(there));
        if own.end_of_app().is_some() && own.end_of_app() == other.end_of_app() {
            return Ok(());
        }
        self.needs_a_start |= own.is_variable_of(self.between.entrances.own);
        if own.kind == Kind::Code {
            let is_as_told = self.store.is_as_told(number);
            is_as_told.map_err(|told| format!("{told} in the store"))?;
            let is_as_told = self.now.is_as_told(there);
            is_as_told.map_err(|told| format!("{told} in the new build"))?;
        }
        if !own.is_alike(other) {
            return Err(format!("{} of the store is another one", own.told()));
        }
        for (own, other) in own.references.iter().zip(&other.references) {
            match (own.to, other.to) {
                (Target::Atom(own), Target::Atom(other)) => {
                    self.follow(Leads::To(Here::Store(own), other));
                }
                (own, other) if own == other => {}
                _ => {
                    let told = format!("does not lead to {}", self.told(other));
                    return Err(told_at(other.at, &told));
                }
            }
        }
        Ok(())
    }

    fn told(&self, reference: &Reference<'_>) -> String {
        match reference.to {
            Target::Atom(number) => self.now.atom(number).told(),
            Target::Name { name, .. } => name.into(),
        }
    }
}

fn pointer_at(data: &Data, place: u64) -> Option<To> {
    let found = data.pointers.binary_search_by_key(&place, |(at, _)| *at);
    Some(data.pointers[found.ok()?].1)
}

impl Data {
    fn part(&self, place: u64, size: u64) -> Vec<u8> {
        let mut part = vec![0; size as usize];
        let bytes = self.bytes.get(place as usize..).unwrap_or_default();
        for (own, byte) in part.iter_mut().zip(bytes) {
            *own = *byte;
        }
        part
    }
}
