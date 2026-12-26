//! What is known of each node for the time in which it waits to be mounted, and of those held by
//! hand also after it. It takes a byte.

#[derive(Clone, Copy)]
pub(crate) struct Marks(u8);

impl Marks {
    pub(crate) const IS_WAITING: Self = Self(1);
    pub(crate) const HAS_BOX: Self = Self(1 << 1);
    pub(crate) const IS_BY_HAND: Self = Self(1 << 2);
    pub(crate) const FOLLOWS: Self = Self(1 << 3);
    pub(crate) const IS_RAISED: Self = Self(1 << 4);
    pub(crate) const HAS_COVERS: Self = Self(1 << 5);

    pub(crate) const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) fn only_if(self, is_so: bool) -> Self {
        Self(self.0 * u8::from(is_so))
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct DraftState(u8);

impl DraftState {
    pub(crate) fn has_any(self, marks: Marks) -> bool {
        self.0 & marks.0 != 0
    }

    pub(crate) fn add(&mut self, marks: Marks) {
        self.0 |= marks.0;
    }

    pub(crate) fn clear(&mut self, marks: Marks) {
        self.0 &= !marks.0;
    }

    pub(crate) fn set(&mut self, mark: Marks, is_so: bool) {
        self.clear(mark);
        self.add(mark.only_if(is_so));
    }

    pub(crate) fn held_by_hand(mut self) -> Self {
        self.add(Marks::IS_BY_HAND);
        self
    }
}
