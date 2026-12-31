//! Where in the code an element was made, which only a build with debug assertions keeps.

use std::fmt;
use std::panic::Location;

use aratu_reactive::{Mistake, Warning, warn};

fn is_of_framework(file: &str) -> bool {
    let mut folders = file.split(['/', '\\']);
    folders.any(|folder| folder.starts_with("aratu-")) && folders.next() == Some("src")
}

/// Returns whether a file is of the app, and not of the framework, the language or another library.
#[doc(hidden)]
pub fn is_of_app(file: &str) -> bool {
    let is_of_library = ["/rustc/", "/.cargo/registry/", "/library/"];
    !is_of_library.iter().any(|folder| file.contains(folder)) && !is_of_framework(file)
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Source {
    #[cfg(debug_assertions)]
    place: Option<&'static Location<'static>>,
    #[cfg(debug_assertions)]
    is_tool: bool,
}

impl Source {
    #[track_caller]
    pub(crate) fn of_caller() -> Self {
        Self {
            #[cfg(debug_assertions)]
            place: Some(Location::caller()),
            #[cfg(debug_assertions)]
            is_tool: false,
        }
    }

    fn of_tool(self) -> Self {
        Self {
            #[cfg(debug_assertions)]
            is_tool: true,
            ..self
        }
    }

    pub(crate) fn place(self) -> Option<&'static Location<'static>> {
        #[cfg(debug_assertions)]
        return self.place;
        #[cfg(not(debug_assertions))]
        None
    }

    pub(crate) fn tell(self, mistake: Mistake) {
        if cfg!(debug_assertions) {
            let place = self.place();
            warn(Warning { mistake, place });
        }
    }

    pub(crate) fn is_tool(self) -> bool {
        #[cfg(debug_assertions)]
        return self.is_tool;
        #[cfg(not(debug_assertions))]
        false
    }
}

impl fmt::Display for Source {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.place() {
            Some(place) => place.fmt(out),
            None => out.write_str("a line that is not known"),
        }
    }
}

impl super::Element {
    /// Tells a mistake in the line that makes the element.
    #[doc(hidden)]
    pub fn tell(&self, mistake: Mistake) {
        self.source.tell(mistake);
    }

    /// Leaves the element out of what the inspector finds.
    #[doc(hidden)]
    pub fn as_tool(mut self) -> Self {
        self.source = self.source.of_tool();
        self
    }
}
