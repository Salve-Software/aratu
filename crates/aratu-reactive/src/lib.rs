//! Fine-grained signals: when a value changes, only the code that read it runs again.

mod effect;
mod ignorable;
mod memo;
mod of_lists;
mod runtime;
mod scope;
mod signal;
#[cfg(test)]
mod tests;

pub use effect::{Effect, effect};
pub use ignorable::{Ignorable, MayBeIgnored};
pub use memo::{Memo, memo};
pub use scope::{Scope, context, on_cleanup, owner, provide, scope};
pub use signal::{Signal, signal};

/// Groups several writes; effects run once, at the end.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    runtime::batch(f)
}

/// Reads signals without creating a dependency.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    runtime::untrack(f)
}

/// Runs `f` outside the current scope; what it creates lives until it is disposed.
pub fn unowned<R>(f: impl FnOnce() -> R) -> R {
    runtime::unowned(f)
}
