//! What a handler may end with.

/// What a handler or an `effect` may return though nothing takes it: something of a type that
/// `MayBeIgnored`, or nothing ever, as `todo!()`.
#[diagnostic::on_unimplemented(
    message = "a handler returns `{Self}`, and nothing takes it",
    label = "is given a handler that returns `{Self}`",
    note = "a future does nothing until it is spawned: `move || spawn(async move {{ … }})`",
    note = "for any other value, end the handler with a semicolon: `move || {{ …; }}`"
)]
pub trait Ignorable {}

/// A type of what a handler may leave alone, such as whether a screen was closed. A future is none,
/// as it does nothing until it is spawned.
pub trait MayBeIgnored {}

impl MayBeIgnored for () {}
impl MayBeIgnored for bool {}

impl<T: MayBeIgnored> Ignorable for T {}

// The type of `todo!()` has no name in Rust yet, but for this one.
trait Returns {
    type Value;
}

impl<T> Returns for fn() -> T {
    type Value = T;
}

impl Ignorable for <fn() -> ! as Returns>::Value {}
