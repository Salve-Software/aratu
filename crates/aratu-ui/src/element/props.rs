//! Property values: fixed, signals, or closures that read signals.

use aratu_reactive::{Memo, Signal, memo};

use super::words::Words;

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
#[diagnostic::on_unimplemented(
    message = "this takes `{T}`, or a signal, a memo or a closure that gives one, and not `{Self}`",
    label = "`{T}`, or what gives one",
    note = "a length has a point, `8.0`; a part of the parent is `.width_fraction(0.5)`; a color is \
            `Rgba::hex(0x2563eb)` or `theme::accent`; sides are `Insets::top(8.0)`; a shadow is \
            `Shadow::new(12.0)`",
    note = "an image is `ImageSource::url(\"https://…\")` or `include_bytes!(\"cover.png\")`; an icon is \
            `icons::STAR`, or `Icon::new(include_str!(\"star.svg\"))`",
    note = "what changes is a signal, or a closure that reads one: `move || width.get() / 2.0`"
)]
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

impl<T> PropBox<T> {
    /// Returns the value if it stays the same, and otherwise what reads it.
    #[doc(hidden)]
    pub fn split(self) -> Result<T, Box<dyn Fn() -> T>> {
        match self.0 {
            Prop::Fixed(value) => Ok(value),
            Prop::Reactive(read) => Err(read),
        }
    }
}

impl<T> IntoProp<T, Fixed> for T {
    fn into_prop(self) -> PropBox<T> {
        PropBox(Prop::Fixed(self))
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

/// A state that a child is made of: a signal or a memo of it, or a closure that returns it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` gives no state",
    label = "this takes a signal, a memo or a closure that returns the state",
    note = "the closure has no arguments, and reads signals: `move || boats.with(Vec::is_empty)`",
    note = "the type of the state is `#[derive(Clone, PartialEq)]`"
)]
pub trait IntoState<T, Kind> {
    #[doc(hidden)]
    fn into_state(self) -> impl Fn() -> T + 'static;
}

impl<T, F: Fn() -> T + 'static> IntoState<T, Reactive> for F {
    fn into_state(self) -> impl Fn() -> T + 'static {
        self
    }
}

impl<T: Clone + 'static> IntoState<T, FromSignal> for Signal<T> {
    fn into_state(self) -> impl Fn() -> T + 'static {
        move || self.get()
    }
}

impl<T: Clone + 'static> IntoState<T, FromSignal> for Memo<T> {
    fn into_state(self) -> impl Fn() -> T + 'static {
        move || self.get()
    }
}

/// A text, a number, a signal of one, or a closure that returns one and runs again when a signal that
/// it reads changes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a text, nor a signal, a memo or a closure that gives one",
    label = "this takes a text, a number or what gives one",
    note = "a function that passes a text on takes it as `impl IntoText<Kind>`"
)]
pub trait IntoText<Kind>: Sized {
    #[doc(hidden)]
    fn into_text(self) -> PropBox<String>;

    // Whether it is `None` comes with it, if it can be.
    #[doc(hidden)]
    fn into_text_if_any(self) -> (PropBox<String>, Option<PropBox<bool>>);

    /// Returns a closure that reads the text, for a component that takes any of them.
    fn into_text_reader(self) -> Box<dyn Fn() -> String> {
        self.into_text().0.reader()
    }
}

fn text_if_any<T: Words>(
    read: impl Fn() -> T + 'static,
) -> (PropBox<String>, Option<PropBox<bool>>) {
    if !T::MAY_BE_NONE {
        return (read_words(read), None);
    }
    let words = memo(move || read().into_words_if_any());
    let is_none = Prop::Reactive(Box::new(move || words.with(Option::is_none)));
    (read_words(move || words.get()), Some(PropBox(is_none)))
}

fn read_words<T: Words>(read: impl Fn() -> T + 'static) -> PropBox<String> {
    PropBox(Prop::Reactive(Box::new(move || read().into_words())))
}

impl<T: Words> IntoText<Fixed> for T {
    fn into_text(self) -> PropBox<String> {
        PropBox(Prop::Fixed(self.into_words()))
    }

    fn into_text_if_any(self) -> (PropBox<String>, Option<PropBox<bool>>) {
        let words = self.into_words_if_any();
        let is_none = T::MAY_BE_NONE.then_some(PropBox(Prop::Fixed(words.is_none())));
        (PropBox(Prop::Fixed(words.unwrap_or_default())), is_none)
    }
}

impl<T: Words, F: Fn() -> T + 'static> IntoText<Reactive> for F {
    fn into_text(self) -> PropBox<String> {
        read_words(self)
    }

    fn into_text_if_any(self) -> (PropBox<String>, Option<PropBox<bool>>) {
        text_if_any(self)
    }
}

impl<T: Words + Clone + 'static> IntoText<FromSignal> for Signal<T> {
    fn into_text(self) -> PropBox<String> {
        read_words(move || self.get())
    }

    fn into_text_if_any(self) -> (PropBox<String>, Option<PropBox<bool>>) {
        text_if_any(move || self.get())
    }
}

impl<T: Words + Clone + 'static> IntoText<FromSignal> for Memo<T> {
    fn into_text(self) -> PropBox<String> {
        read_words(move || self.get())
    }

    fn into_text_if_any(self) -> (PropBox<String>, Option<PropBox<bool>>) {
        text_if_any(move || self.get())
    }
}

#[cfg(test)]
mod tests {
    use crate::{Element, Headless, IntoProp, IntoText, column, memo, show, signal, text};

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

    #[test]
    fn a_text_is_made_of_words_and_of_numbers() {
        fn shout<Kind>(words: impl IntoText<Kind>) -> Element {
            let words = words.into_text_reader();
            text(move || words().to_uppercase())
        }
        let (count, name) = (signal(7), "Ana".to_owned());
        let half = memo(move || f64::from(count.get()) / 2.0);
        let app = Headless::new(400.0, 400.0, 1.0, move || {
            let first = [text(&name), text(&*name), text('é'), text(-3), text(count)];
            let is_many = move || if count.get() > 5 { "many" } else { "few" };
            column()
                .children(first)
                .child(text(half))
                .child(text(move || count.get() * 2))
                .child(shout(is_many))
        });
        assert_eq!(
            app.read(),
            ["Ana", "Ana", "é", "-3", "7", "3.5", "14", "MANY"]
        );
    }
}
