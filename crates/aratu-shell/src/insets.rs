//! How far something reaches in from the sides of a screen.

/// Distances from the edges of a rectangle, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    const ZERO: Self = Self::all(0.0);

    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub const fn horizontal(value: f32) -> Self {
        Self {
            left: value,
            right: value,
            ..Self::ZERO
        }
    }

    pub const fn vertical(value: f32) -> Self {
        Self {
            top: value,
            bottom: value,
            ..Self::ZERO
        }
    }

    pub const fn top(value: f32) -> Self {
        Self {
            top: value,
            ..Self::ZERO
        }
    }

    pub const fn right(value: f32) -> Self {
        Self {
            right: value,
            ..Self::ZERO
        }
    }

    pub const fn bottom(value: f32) -> Self {
        Self {
            bottom: value,
            ..Self::ZERO
        }
    }

    pub const fn left(value: f32) -> Self {
        Self {
            left: value,
            ..Self::ZERO
        }
    }
}

impl std::ops::Add for Insets {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            top: self.top + other.top,
            right: self.right + other.right,
            bottom: self.bottom + other.bottom,
            left: self.left + other.left,
        }
    }
}
