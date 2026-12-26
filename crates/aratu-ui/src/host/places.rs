//! Where what an element has is among all that others have, in a column by the slot of the element.

use super::columns::lengthen;

const NOWHERE: u32 = u32::MAX;

#[derive(Default)]
pub(crate) struct Places(Vec<u32>);

fn known(place: u32) -> Option<usize> {
    (place != NOWHERE).then_some(place as usize)
}

impl Places {
    pub(crate) fn get(&self, node: usize) -> Option<usize> {
        known(self.0[node])
    }

    pub(crate) fn has(&self, node: usize) -> bool {
        self.0[node] != NOWHERE
    }

    // For a column that is not as long as the others.
    pub(crate) fn find(&self, node: usize) -> Option<usize> {
        known(*self.0.get(node)?)
    }

    pub(crate) fn set(&mut self, node: usize, place: usize) {
        self.0[node] = place as u32;
    }

    pub(crate) fn take(&mut self, node: usize) -> Option<usize> {
        known(std::mem::replace(&mut self.0[node], NOWHERE))
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = Option<usize>> + '_ {
        self.0.iter().copied().map(known)
    }

    pub(crate) fn forget_all(&mut self) {
        self.0.fill(NOWHERE);
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn grow(&mut self, len: usize) {
        lengthen(&mut self.0, len, NOWHERE);
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
        self.0.shrink_to_fit();
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.0.capacity() * size_of::<u32>()
    }
}
