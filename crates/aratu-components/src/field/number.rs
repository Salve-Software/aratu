//! A field for a number, which its signal has as soon as what is typed is one.

pub(crate) mod range;
pub(crate) mod reading;
mod writing;

use std::rc::Rc;

use aratu_ui::{Element, Ignorable, IntoProp, IntoText, ReturnKey, Signal, Words, signal};

use super::{TextField, text_field};
use crate::form::{Checked, Form};
use crate::stepper::number::Number;
use range::{Ends, IntoNumberRange};
use writing::{ProblemIn, Writing};

type Read<T> = Rc<dyn Fn() -> T>;

/// What a `number_field` changes: an integer, a float, or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a number for a field",
    label = "this takes a signal of an integer or a float, as `signal(2)`, or of an `Option` of one"
)]
pub trait FieldNumber: Copy + PartialEq + 'static {
    #[doc(hidden)]
    type Number: Number;
    #[doc(hidden)]
    const MAY_BE_NONE: bool;

    #[doc(hidden)]
    fn of(number: Option<Self::Number>) -> Option<Self>;

    #[doc(hidden)]
    fn number(self) -> Option<Self::Number>;
}

impl<T: Number> FieldNumber for T {
    type Number = T;
    const MAY_BE_NONE: bool = false;

    fn of(number: Option<T>) -> Option<Self> {
        number
    }

    fn number(self) -> Option<T> {
        Some(self)
    }
}

impl<T: Number> FieldNumber for Option<T> {
    type Number = T;
    const MAY_BE_NONE: bool = true;

    fn of(number: Option<T>) -> Option<Self> {
        Some(number)
    }

    fn number(self) -> Option<T> {
        self
    }
}

/// A number field that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct NumberField<V: FieldNumber> {
    field: TextField,
    text: Signal<String>,
    value: Signal<V>,
    ends: Read<Ends<V::Number>>,
    decimals: Option<u8>,
    disabled: Option<Read<bool>>,
    form: Option<Form>,
    is_required: bool,
    problem_in: Option<ProblemIn<V>>,
    on_submit: Option<Box<dyn FnMut(V)>>,
    on_blur: Option<Box<dyn FnMut(V)>>,
}

/// A field for a number in a range, as `1..=9_999` or `0.0..`. Its signal has an integer, a float or an `Option` of
/// one: what is typed once it is in the range, and until then the number from before. An empty field is `None`.
#[track_caller]
pub fn number_field<V: FieldNumber, Kind>(
    value: Signal<V>,
    range: impl IntoNumberRange<V::Number, Kind>,
) -> NumberField<V> {
    let text = signal(String::new());
    NumberField {
        field: text_field(text),
        text,
        value,
        ends: range.into_ends().into(),
        decimals: None,
        disabled: None,
        form: None,
        is_required: false,
        problem_in: None,
        on_submit: None,
        on_blur: None,
    }
}

impl<V: FieldNumber> NumberField<V> {
    /// Shows a label over the field.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.field = self.field.label(label);
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.field = self.field.placeholder(placeholder);
        self
    }

    /// Writes the number with so many decimals, as 2 for a price, and rounds to them what is typed.
    pub fn decimals(mut self, decimals: u8) -> Self {
        debug_assert!(
            !V::Number::IS_WHOLE,
            "a whole number has no `decimals`: the signal of this field is to have an `f64`"
        );
        self.decimals = Some(decimals);
        self
    }

    /// Sets what the return key says, such as `ReturnKey::Send`.
    pub fn return_key(mut self, key: ReturnKey) -> Self {
        self.field = self.field.return_key(key);
        self
    }

    /// Called with the number on the return key, if nothing is wrong with it.
    pub fn on_submit<R: Ignorable>(mut self, mut handler: impl FnMut(V) -> R + 'static) -> Self {
        self.on_submit = Some(Box::new(move |value| {
            handler(value);
        }));
        self
    }

    /// Called with the number when the field is left, as to send it once and not at each digit.
    pub fn on_blur<R: Ignorable>(mut self, mut handler: impl FnMut(V) -> R + 'static) -> Self {
        self.on_blur = Some(Box::new(move |value| {
            handler(value);
        }));
        self
    }

    /// Binds whether the field is written in to a signal, both ways. Setting it opens the keyboard.
    pub fn focused(mut self, focused: Signal<bool>) -> Self {
        self.field = self.field.focused(focused);
        self
    }

    /// Shows its number and takes no other while `disabled` is true. The return key passes over it.
    pub fn disabled<Kind>(mut self, disabled: impl IntoProp<bool, Kind>) -> Self {
        self.disabled = Some(disabled.into_reader().into());
        self
    }

    /// Shows what is wrong with the number, while there is such a text. That it is none, or not in the
    /// range, the field tells by itself.
    pub fn error<Kind>(mut self, error: impl IntoText<Kind>) -> Self {
        self.field = self.field.error(error);
        self
    }

    /// Has `form.check()` find the field wrong while it has no number in the range, also if it is empty.
    pub fn required(mut self, form: Form) -> Self {
        self.form = Some(form);
        self.is_required = true;
        self
    }

    /// Shows what `problem_in` returns for the number, once the user left the field or `form.check()` was
    /// called, which also finds wrong what is not in the range.
    pub fn check<W: Words>(
        mut self,
        form: Form,
        problem_in: impl Fn(V) -> Option<W> + 'static,
    ) -> Self {
        self.form = Some(form);
        self.problem_in = Some(Box::new(move |value| problem_in(value).map(W::into_words)));
        self
    }
}

impl<V: FieldNumber> From<NumberField<V>> for Element {
    #[track_caller]
    fn from(number: NumberField<V>) -> Self {
        let (text, value, is_off) = (number.text, number.value, number.disabled);
        let writing = Writing::new(text, value, number.ends, number.decimals);
        let problem = writing.problem(number.is_required, number.problem_in, is_off.clone());
        writing.tell_in_time(problem);
        let mut field = number.field.keyboard(writing.keyboard());
        let checked = Checked {
            problem,
            is_told: writing.is_told,
            is_focused: field.is_focused,
        };
        if let Some(form) = number.form {
            form.add(checked);
        }
        field.checked = Some(checked);
        if let Some(is_off) = is_off {
            field = field.disabled(move || is_off());
        }
        if let Some(mut on_submit) = number.on_submit {
            let writing = writing.clone();
            field = field.on_submit(move |_| {
                writing.leave(problem);
                if problem.with_untracked(Option::is_none) {
                    on_submit(value.get_untracked());
                }
            });
        }
        let mut on_blur = number.on_blur;
        let field = field.on_blur(move |_| {
            if text.is_alive() {
                writing.leave(problem);
            }
            if let Some(on_blur) = on_blur.as_mut().filter(|_| value.is_alive()) {
                on_blur(value.get_untracked());
            }
        });
        field.into()
    }
}
