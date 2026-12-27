//! Fine-grained signals: when a value changes, only the code that read it runs again.

#[cfg(feature = "hosted")]
pub mod apps;
mod binding;
mod effect;
mod ignorable;
mod memo;
mod of_lists;
mod runtime;
mod scope;
mod signal;
#[cfg(test)]
mod tests;
mod warning;

pub use binding::binding;
pub use effect::{Effect, effect};
pub use ignorable::{Ignorable, MayBeIgnored};
pub use memo::{Memo, memo};
pub use runtime::counted::take_runs;
pub use scope::{Scope, context, on_cleanup, owner, provide, scope};
pub use signal::{Signal, signal, signal_per_app};
#[doc(hidden)]
pub use warning::{Mistake, Warning, take_warnings, warn};

/// Groups several writes; effects run once, at the end.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    runtime::batch(f)
}

/// Reads signals without creating a dependency.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    runtime::once::describing(false, || runtime::untrack(f))
}

/// Returns whether what is read now is followed, as by an effect.
#[doc(hidden)]
pub fn is_tracking() -> bool {
    runtime::is_tracking()
}

/// Runs the code of an app that describes an element, once. In development, a signal that it reads
/// and that changes later is told.
#[doc(hidden)]
pub fn describing<R>(f: impl FnOnce() -> R) -> R {
    runtime::once::describing(true, f)
}

/// Runs a function that reads signals for the code that calls it, whose line is the one to tell.
#[doc(hidden)]
#[cfg_attr(debug_assertions, track_caller)]
pub fn reading<R>(f: impl FnOnce() -> R) -> R {
    runtime::once::reading(f)
}

/// Runs `f` outside the current scope; what it creates lives until it is disposed.
pub fn unowned<R>(f: impl FnOnce() -> R) -> R {
    runtime::unowned(f)
}
