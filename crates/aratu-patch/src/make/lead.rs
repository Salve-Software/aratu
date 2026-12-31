//! Where something that a patch refers to is: in the program, in the patch itself, or in the system.

use super::Impossible;
use super::atoms::{Kind, Reference, Target};
use super::pack::{Between, Packer};
use super::program::Place;
use super::relocations::Sort;
use crate::{OfSystem, To};

const POINTER: u64 = 8;
pub(super) const HEADER_ON_APPLE: &str = "___dso_handle";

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

impl<'a> Packer<'a, '_> {
    pub(super) fn lead(&mut self, reference: &Reference<'a>) -> Result<To, Impossible> {
        let away = reference.away;
        let number = match reference.to {
            Target::Atom(number) => number,
            Target::Name { name, is_weak } => return self.outside(reference, name, is_weak),
        };
        let atom = self.atom(number);
        if let Some(place) = self.place_in_store(number)? {
            return Ok(To::Program(place.wrapping_add_signed(away)));
        }
        if atom.kind == Kind::Code {
            let function = To::Function(self.number_of(number));
            return (away == 0)
                .then_some(function)
                .ok_or_else(|| Impossible::unknown_way(atom));
        }
        let place = self.data.place_of(number, atom)?;
        let place = place.checked_add_signed(away).map(To::Data);
        place.ok_or_else(|| Impossible::unknown_way(atom))
    }

    fn outside(
        &mut self,
        reference: &Reference<'a>,
        name: &str,
        may_be_missing: bool,
    ) -> Result<To, Impossible> {
        let (Between { store, now, .. }, away) = (self.between, reference.away);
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
            Some(Place::Many) => return Err(Impossible::named_twice(name)),
            None => {}
        }
        if name.is_empty() || away != 0 || now.place_of(name).is_some() {
            return Err(Impossible(format!(
                "{name} is of a library that the app in the store does not have"
            )));
        }
        let own = self.known_to_system(name)?;
        let way_there = self.linked.calls.get(name);
        if let Some(way_there) = way_there.filter(|_| reference.sort == Sort::Whole) {
            return Ok(To::Program(*way_there));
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

    fn known_to_system<'n>(&self, name: &'n str) -> Result<&'n str, Impossible> {
        let Between { store, now, .. } = self.between;
        let own = name.strip_prefix('_').filter(|_| store.is_apple);
        let own = own.unwrap_or(name);
        let is_as_others = now.takes(name) && !is_called_in_its_own_way(own);
        is_as_others.then_some(own).ok_or_else(|| {
            Impossible(format!(
                "{name} is called, which only code of the processor can do"
            ))
        })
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
                let twins = compared.twins[number].iter();
                let mut linked = twins.filter_map(|twin| self.linked.constants.get(twin).copied());
                let place = places.find(has_it).or_else(|| linked.find(has_it));
                Ok(place.or_else(|| is_any_as_good.then(find)?))
            }
            _ => match places.next() {
                Some((name, Place::Many)) => Err(Impossible::named_twice(name)),
                Some((_, Place::At(place))) => Ok(Some(place)),
                None => Ok(None),
            },
        }
    }

    pub(super) fn place_with(&mut self, reference: &Reference<'a>) -> Result<To, Impossible> {
        if let Target::Name { name, .. } = reference.to
            && let Some(slot) = self.linked.slots.get(name)
            && self.between.now.takes(name)
        {
            self.known_to_system(name)?;
            return Ok(To::Program(*slot));
        }
        let to = self.lead(reference)?;
        if let Some(place) = self.slots.get(&to) {
            return Ok(To::Data(*place));
        }
        let place = self.data.room_for(POINTER, POINTER);
        self.data.pointers.push((place, to));
        self.slots.insert(to, place);
        Ok(To::Data(place))
    }

    pub(super) fn distance_in_thread(&self, reference: &Reference<'a>) -> Result<u64, Impossible> {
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
}
