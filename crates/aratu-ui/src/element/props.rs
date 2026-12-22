//! Values an element is given, fixed or read from signals.

pub(crate) enum Prop<T> {
    Fixed(T),
    Reactive(Box<dyn Fn() -> T>),
}

impl<T> Prop<T> {
    /// What it is, or `meanwhile` with what tells it from then on.
    pub(crate) fn split(self, meanwhile: T) -> (T, Option<Box<dyn Fn() -> T>>) {
        match self {
            Self::Fixed(value) => (value, None),
            Self::Reactive(read) => (meanwhile, Some(read)),
        }
    }
}

/// Marks a fixed value in `IntoProp`.
pub struct Fixed;

/// Marks a reactive closure in `IntoProp`.
pub struct Reactive;

/// Accepts a value or a closure that reads signals; the closure runs again when they change.
pub trait IntoProp<T, Kind> {
    #[doc(hidden)]
    fn into_prop(self) -> PropBox<T>;
}

#[doc(hidden)]
pub struct PropBox<T>(pub(crate) Prop<T>);

impl<T> IntoProp<T, Fixed> for T {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Fixed(self))
    }
}

impl IntoProp<String, Fixed> for &str {
    fn into_prop(self) -> PropBox<String> {
        PropBox(Prop::Fixed(self.to_owned()))
    }
}

impl<T, F: Fn() -> T + 'static> IntoProp<T, Reactive> for F {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Reactive(Box::new(self)))
    }
}
