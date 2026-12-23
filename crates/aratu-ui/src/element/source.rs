//! Where in the code an element was made, which only an app in development keeps.

#[cfg(feature = "inspector")]
use std::panic::Location;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Source {
    #[cfg(feature = "inspector")]
    pub(crate) place: Option<&'static Location<'static>>,
    #[cfg(feature = "inspector")]
    pub(crate) is_tool: bool,
}

impl Source {
    #[track_caller]
    pub(crate) fn of_caller() -> Self {
        Self {
            #[cfg(feature = "inspector")]
            place: Some(Location::caller()),
            #[cfg(feature = "inspector")]
            is_tool: false,
        }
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
