//! The names under a chart, numbered in the order in which its items say them.

use std::rc::Rc;

use rustc_hash::FxHashMap;

#[derive(Clone, Debug, Default)]
pub(crate) struct Named {
    names: Vec<Rc<str>>,
    numbers: FxHashMap<Rc<str>, usize>,
}

impl PartialEq for Named {
    fn eq(&self, other: &Self) -> bool {
        self.names == other.names
    }
}

impl Named {
    pub(crate) fn number(&mut self, name: Rc<str>) -> usize {
        if let Some(number) = self.number_of(&name) {
            return number;
        }
        let next = self.names.len();
        self.numbers.insert(Rc::clone(&name), next);
        self.names.push(name);
        next
    }

    pub(crate) fn number_of(&self, name: &str) -> Option<usize> {
        self.numbers.get(name).copied()
    }

    pub(crate) fn name(&self, number: f64) -> Option<&str> {
        self.names.get(number as usize).map(|name| &**name)
    }

    pub(crate) fn all(&self) -> &[Rc<str>] {
        &self.names
    }
}
