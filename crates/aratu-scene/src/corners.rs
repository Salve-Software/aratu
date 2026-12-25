use std::ops::{BitAnd, BitOr};

/// A set of corners of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Corners(pub(crate) u8);

impl Corners {
    pub const NONE: Self = Self(0);
    pub const TOP_LEFT: Self = Self(1);
    pub const TOP_RIGHT: Self = Self(2);
    pub const BOTTOM_LEFT: Self = Self(4);
    pub const BOTTOM_RIGHT: Self = Self(8);
    pub const TOP: Self = Self(3);
    pub const BOTTOM: Self = Self(12);
    pub const LEFT: Self = Self(5);
    pub const RIGHT: Self = Self(10);
    pub const ALL: Self = Self(15);

    /// Returns a bit per corner: top left, top right, bottom left, bottom right.
    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl Default for Corners {
    fn default() -> Self {
        Self::ALL
    }
}

impl BitAnd for Corners {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl BitOr for Corners {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_add_up() {
        assert_eq!(Corners::TOP_LEFT | Corners::TOP_RIGHT, Corners::TOP);
        assert_eq!(Corners::LEFT | Corners::RIGHT, Corners::ALL);
        assert!(Corners::LEFT.contains(Corners::BOTTOM_LEFT));
        assert!(!Corners::LEFT.contains(Corners::BOTTOM));
    }
}
