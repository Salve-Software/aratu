//! Property values: fixed, signals, or closures that read signals.

use aratu_reactive::{Memo, Signal};

pub(crate) enum Prop<T> {
    Fixed(T),
    Reactive(Box<dyn Fn() -> T>),
}

impl<T> Prop<T> {
    pub(crate) fn split(self, meanwhile: T) -> (T, Option<Box<dyn Fn() -> T>>) {
        match self {
            Self::Fixed(value) => (value, None),
            Self::Reactive(read) => (meanwhile, Some(read)),
        }
    }
}

impl<T: Clone + 'static> Prop<T> {
    pub(crate) fn reader(self) -> Box<dyn Fn() -> T> {
        match self {
            Self::Fixed(value) => Box::new(move || value.clone()),
            Self::Reactive(read) => read,
        }
    }
}

impl<T: Clone> Prop<T> {
    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        match self {
            Self::Fixed(value) => Ok(Self::Fixed(value.clone())),
            Self::Reactive(_) => Err("what reads signals"),
        }
    }
}

pub(crate) fn copied<T: Clone>(prop: Option<&Prop<T>>) -> Result<Option<Prop<T>>, &'static str> {
    prop.map(Prop::copied).transpose()
}

impl<T: Copy> Prop<T> {
    pub(crate) fn fixed(&self) -> Option<T> {
        match self {
            Self::Fixed(value) => Some(*value),
            Self::Reactive(_) => None,
        }
    }
}

pub struct Fixed;

pub struct Reactive;

pub struct FromSignal;

/// A value, a signal, or a closure that reads signals and runs again when they change.
pub trait IntoProp<T, Kind>: Sized {
    #[doc(hidden)]
    fn into_prop(self) -> PropBox<T>;

    /// Returns a closure that reads the value, for a component that takes any of the three.
    fn into_reader(self) -> Box<dyn Fn() -> T>
    where
        T: Clone + 'static,
    {
        self.into_prop().0.reader()
    }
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

impl<T: Clone + 'static> IntoProp<T, FromSignal> for Signal<T> {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Reactive(Box::new(move || self.get())))
    }
}

impl<T: Clone + 'static> IntoProp<T, FromSignal> for Memo<T> {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Reactive(Box::new(move || self.get())))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Element, Headless, IntoProp, column, memo, show, signal, text};

    fn badge<Kind>(count: impl IntoProp<u32, Kind>) -> Element {
        let count = count.into_reader();
        text(move || format!("{} new", count()))
    }

    #[test]
    fn a_property_takes_a_value_a_signal_a_memo_or_a_closure() {
        let (name, count) = (signal("Ana".to_owned()), signal(1));
        let greeting = memo(move || format!("Hi, {}", name.get()));
        let mut app = Headless::new(400.0, 400.0, 1.0, move || {
            column()
                .child(text("Mail"))
                .child(text(name))
                .child(text(greeting))
                .child(text(move || name.with(|name| name.to_uppercase())))
                .child(badge(7))
                .child(badge(count))
                .child(show(true, move || badge(move || count.get() * 2)))
        });
        assert_eq!(
            app.read().join(" "),
            "Mail Ana Hi, Ana ANA 7 new 1 new 2 new"
        );
        name.set("Bia".into());
        count.set(4);
        app.settle();
        assert_eq!(
            app.read().join(" "),
            "Mail Bia Hi, Bia BIA 7 new 4 new 8 new"
        );
    }
}
