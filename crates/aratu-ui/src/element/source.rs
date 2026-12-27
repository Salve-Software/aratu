//! Where in the code an element was made, which only an app in development keeps.

use std::fmt;
#[cfg(any(feature = "inspector", debug_assertions))]
use std::panic::Location;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Source {
    #[cfg(any(feature = "inspector", debug_assertions))]
    pub(crate) place: Option<&'static Location<'static>>,
    #[cfg(feature = "inspector")]
    pub(crate) is_tool: bool,
}

impl Source {
    #[track_caller]
    pub(crate) fn of_caller() -> Self {
        Self {
            #[cfg(any(feature = "inspector", debug_assertions))]
            place: Some(Location::caller()),
            #[cfg(feature = "inspector")]
            is_tool: false,
        }
    }
}

#[cfg(any(feature = "inspector", debug_assertions))]
impl Source {
    pub(crate) fn place(self) -> Option<&'static Location<'static>> {
        self.place
    }
}

#[cfg(not(any(feature = "inspector", debug_assertions)))]
impl Source {
    pub(crate) fn place(self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
}

impl fmt::Display for Source {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        #[cfg(any(feature = "inspector", debug_assertions))]
        if let Some(place) = self.place {
            return place.fmt(out);
        }
        out.write_str("a line that is not known")
    }
}

#[cfg(feature = "inspector")]
impl super::Element {
    /// Leaves the element out of what the inspector finds.
    #[doc(hidden)]
    pub fn as_tool(mut self) -> Self {
        self.source.is_tool = true;
        self
    }
}
