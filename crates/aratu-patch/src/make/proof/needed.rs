//! Whether a patch has nothing but what the app comes to, and is for these two builds.

use super::{Here, Proof};

const POINTER: u64 = 8;

impl Proof<'_, '_> {
    pub(super) fn has_only_what_is_needed(&self) -> Result<(), &'static str> {
        self.has_only_data_that_is_needed()?;
        let functions = self.known.iter();
        let functions = functions.filter(|(here, _)| matches!(here, Here::Function(_)));
        if functions.count() != self.patch.functions.len() {
            return Err("nothing leads to one of its functions");
        }
        let (store, now) = (self.between.store, self.between.now);
        let is_new = |library: &&&[u8]| !store.libraries.contains(library);
        let libraries = now.libraries.iter().filter(is_new);
        let libraries = libraries.map(|name| String::from_utf8_lossy(name));
        let is_entrance = |name: &str| {
            self.between.entrances.roots.contains(&name)
                && self.between.after.named.contains_key(name)
        };
        let is_for_these = self.patch.build == store.build
            && self.patch.new_build == now.build
            && libraries.eq(self.patch.libraries.iter().map(String::as_str))
            && self.patch.roots.iter().all(|root| is_entrance(&root.name));
        is_for_these.then_some(()).ok_or("it is for another app")
    }

    fn has_only_data_that_is_needed(&self) -> Result<(), &'static str> {
        let data = &self.patch.data;
        let of_atoms = self.in_data.iter();
        let of_atoms = of_atoms.map(|(atom, place)| (*place, place + self.now.atom(*atom).size));
        let addresses = self.kept_addresses.iter();
        let mut parts: Vec<(u64, u64)> = of_atoms.collect();
        parts.extend(addresses.map(|place| (*place, place + POINTER)));
        parts.sort_unstable();
        let next = parts.iter().skip(1).map(|part| part.0).chain([data.size]);
        if parts.iter().zip(next).any(|((_, end), next)| *end > next) {
            return Err("two parts of its data are in one place");
        }
        let is_of_an_atom = |at: u64| {
            let after = parts.partition_point(|(start, _)| *start <= at);
            let part = after.checked_sub(1).map(|last| parts[last]);
            part.is_some_and(|(start, end)| at < end && !self.kept_addresses.contains(&start))
        };
        let mut bytes = (0..).zip(&data.bytes).filter(|(_, byte)| **byte != 0);
        let is_all_needed = bytes.all(|(at, _)| is_of_an_atom(at));
        (is_all_needed && data.pointers.len() == self.count_of_pointers)
            .then_some(())
            .ok_or("nothing leads to a part of its data")
    }
}
