//! Whether the children of a node have places, and for which height of it: one that is given, or that
//! of its content.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Laid {
    Never,
    Free,
    Given,
    FreeAsIfGiven,
    GivenAsIfFree,
}

impl Laid {
    pub(crate) fn new(is_given: bool, minds_height: bool) -> Self {
        match (is_given, minds_height) {
            (false, true) => Self::Free,
            (false, false) => Self::FreeAsIfGiven,
            (true, true) => Self::Given,
            (true, false) => Self::GivenAsIfFree,
        }
    }

    pub(crate) fn holds_if(self, is_given: bool) -> bool {
        match self {
            Self::Never => false,
            Self::Free => !is_given,
            Self::Given => is_given,
            Self::FreeAsIfGiven | Self::GivenAsIfFree => true,
        }
    }

    pub(crate) fn minds_height(self) -> bool {
        matches!(self, Self::Free | Self::Given)
    }

    pub(crate) fn once_something_inside_minds(self) -> Option<Self> {
        match self {
            Self::FreeAsIfGiven => Some(Self::Free),
            Self::GivenAsIfFree => Some(Self::Given),
            Self::Never | Self::Free | Self::Given => None,
        }
    }
}
