//! What a linker keeps although nothing is seen to lead to it, as it puts parts of a section one after another. A program
//! that has other ones than the store would not find them.

use super::atoms::{Atom, Target};
use super::pack::Between;
use super::{Entrances, Impossible};

impl Between<'_, '_> {
    pub(super) fn refuse_other_entrances(&self) -> Result<(), Impossible> {
        let Entrances {
            roots,
            stay,
            shared,
            ..
        } = self.entrances;
        let is_known = |name: &&str| roots.contains(name) || stay.contains(name);
        let atoms = self.after.all.iter().enumerate();
        for (_, atom) in atoms.filter(|(number, _)| self.compared.is_changed(*number)) {
            if atom.is_for_system {
                return Err(Impossible(format!(
                    "{} changed, or what it leads to, and the system reads it before the app begins",
                    atom.told()
                )));
            }
            if let Some(name) = atom.names.iter().find(|name| shared.contains(name)) {
                return Err(Impossible(format!(
                    "{name} is another one than in the store, which tells an update by it how the app began"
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

    pub(super) fn refuse_what_nobody_leads_to(&self) -> Result<(), Impossible> {
        let atoms = &self.after.all;
        let mut is_reached = vec![false; atoms.len()];
        let mut next: Vec<usize> = (0..atoms.len()).collect();
        next.retain(|number| self.is_a_start(&atoms[*number]));
        while let Some(number) = next.pop() {
            if std::mem::replace(&mut is_reached[number], true) {
                continue;
            }
            let references = atoms[number].references.iter();
            next.extend(references.filter_map(|reference| match reference.to {
                Target::Atom(number) => Some(number),
                Target::Name { .. } => None,
            }));
        }
        let mut names = self.after.named.iter();
        let left = names.find(|(name, number)| {
            let is_there = self.now.place_of(name).is_some();
            is_there && !is_reached[**number] && self.compared.is_changed(**number)
        });
        left.map_or(Ok(()), |(name, _)| {
            Err(Impossible(format!(
                "{name} changed, or is new, and is found in a way that is not known"
            )))
        })
    }

    fn is_a_start(&self, atom: &Atom<'_>) -> bool {
        let is_entered = |name: &&str| {
            let entrances = self.entrances;
            entrances.roots.contains(name) || entrances.stay.contains(name) || self.now.gives(name)
        };
        atom.is_for_system || atom.end_of_app().is_some() || atom.names.iter().any(is_entered)
    }
}
