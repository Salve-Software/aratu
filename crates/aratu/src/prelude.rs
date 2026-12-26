//! What most files of an app use: all of `aratu`, its `components`, and `persisted` of its `system`.
//!
//! ```
//! use aratu::prelude::*;
//!
//! fn counter() -> Element {
//!     let count = signal(0);
//!     text(count).on_tap(move || count.update(|count| *count += 1))
//! }
//! ```

pub use crate::*;
#[cfg(feature = "components")]
pub use aratu_components::*;
#[cfg(feature = "system")]
pub use aratu_system::persisted;
