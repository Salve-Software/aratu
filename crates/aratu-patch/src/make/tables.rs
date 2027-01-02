//! The tables of functions that choose by a number. They are one after another, and nothing says where one ends but that
//! the next one is used. Of anything else, a place inside of it is a part of it.

use std::borrow::Cow;
use std::collections::HashMap;

use super::atoms::{Atom, Atoms, Target};

impl Atoms<'_> {
    pub(super) fn split_tables(&mut self) {
        let mut cuts: HashMap<usize, Vec<u64>> = HashMap::new();
        for reference in self.all.iter().flat_map(|atom| &atom.references) {
            if let Target::Atom(number) = reference.to
                && self.all[number].is_of_tables()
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

impl Atom<'_> {
    fn is_of_tables(&self) -> bool {
        self.has_tables && self.references.is_empty()
    }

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
