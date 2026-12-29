//! What few elements have, in a list with no gaps, and found by the slot of the element.

use rustc_hash::FxHashMap;

use super::places::Places;

const SLOTS_AT_ONCE: usize = 64;

// Most of what few elements have is had by none, and it costs far less to ask that first.
pub(crate) fn take_of<T>(few: &mut FxHashMap<usize, T>, node: usize) -> Option<T> {
    if few.is_empty() {
        return None;
    }
    few.remove(&node)
}

pub(crate) struct ByNode<T> {
    places: Places,
    all: Vec<(u32, T)>,
}

impl<T> Default for ByNode<T> {
    fn default() -> Self {
        Self {
            places: Places::default(),
            all: Vec::new(),
        }
    }
}

impl<T> ByNode<T> {
    pub(crate) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub(crate) fn holds(&self, node: usize) -> bool {
        self.places.find(node).is_some()
    }

    pub(crate) fn get(&self, node: usize) -> Option<&T> {
        let place = self.places.find(node)?;
        Some(&self.all[place].1)
    }

    pub(crate) fn get_mut(&mut self, node: usize) -> Option<&mut T> {
        let place = self.places.find(node)?;
        Some(&mut self.all[place].1)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        self.all.iter().map(|(node, value)| (*node as usize, value))
    }

    pub(crate) fn insert(&mut self, node: usize, value: T) {
        if let Some(before) = self.get_mut(node) {
            *before = value;
            return;
        }
        if node >= self.places.len() {
            self.places.grow((node + 1).next_multiple_of(SLOTS_AT_ONCE));
        }
        self.places.set(node, self.all.len());
        self.all.push((node as u32, value));
    }

    pub(crate) fn get_or_insert_with(&mut self, node: usize, make: impl FnOnce() -> T) -> &mut T {
        if !self.holds(node) {
            self.insert(node, make());
        }
        self.get_mut(node).expect("just inserted")
    }

    pub(crate) fn remove(&mut self, node: usize) -> Option<T> {
        let place = self.places.find(node)?;
        self.places.take(node);
        let (_, value) = self.all.swap_remove(place);
        if let Some((moved, _)) = self.all.get(place) {
            self.places.set(*moved as usize, place);
        }
        Some(value)
    }

    pub(crate) fn shrink_to(&mut self, spare: usize) {
        self.all.shrink_to(spare);
    }

    pub(crate) fn truncate(&mut self, nodes: usize) {
        self.places.truncate(nodes);
        self.all.shrink_to_fit();
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.places.bytes() + self.all.capacity() * size_of::<(u32, T)>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_leaves_the_others_where_they_are_found() {
        let mut names = ByNode::default();
        assert!(names.get(900).is_none() && names.remove(900).is_none());
        for node in [3, 700, 0, 65] {
            names.insert(node, node.to_string());
        }
        assert_eq!(names.remove(3).as_deref(), Some("3"));
        assert!(!names.holds(3) && names.remove(3).is_none());
        for node in [700, 0, 65] {
            assert_eq!(names.get(node), Some(&node.to_string()));
        }
        assert!(names.get(1).is_none());

        names.insert(700, "another".into());
        *names.get_or_insert_with(3, String::new) += "back";
        *names.get_or_insert_with(3, String::new) += " again";
        assert_eq!(names.get(700).map(String::as_str), Some("another"));
        assert_eq!(names.get(3).map(String::as_str), Some("back again"));
        for node in [65, 700, 0, 3] {
            assert!(names.remove(node).is_some());
        }
        assert!(names.all.is_empty());
    }
}
