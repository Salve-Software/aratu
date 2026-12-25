use std::ops::{Deref, DerefMut};

/// A vector for what most have nothing of. It is as wide as a pointer while it is empty, and not as
/// three.
#[derive(Clone, Debug)]
#[expect(
    clippy::box_collection,
    reason = "its width counts, and it is seldom read"
)]
pub struct RareVec<T>(Option<Box<Vec<T>>>);

impl<T> Default for RareVec<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Deref for RareVec<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }
}

impl<T> DerefMut for RareVec<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        self.0.as_deref_mut().map_or(&mut [], Vec::as_mut_slice)
    }
}

impl<T: PartialEq> PartialEq for RareVec<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T> From<Vec<T>> for RareVec<T> {
    fn from(all: Vec<T>) -> Self {
        Self((!all.is_empty()).then(|| Box::new(all)))
    }
}

impl<T> RareVec<T> {
    /// Returns the vector to add to, which takes memory even if nothing is added.
    pub fn make(&mut self) -> &mut Vec<T> {
        self.0.get_or_insert_default()
    }

    pub fn clear(&mut self) {
        if let Some(all) = &mut self.0 {
            all.clear();
        }
    }

    pub fn capacity(&self) -> usize {
        self.0.as_ref().map_or(0, |all| all.capacity())
    }
}
