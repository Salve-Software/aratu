//! What is a text by itself.

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use crate::written::numbers::write_plainly;

/// A text or a number, which an element shows as it is written.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a text",
    label = "a text is a `String`, a `&str`, a `char`, a number, or an `Option` of one",
    note = "`format!` makes one of a value that has `Display` or `Debug`: `format!(\"{{value}}\")`"
)]
pub trait Words: Sized {
    #[doc(hidden)]
    const MAY_BE_NONE: bool = false;

    #[doc(hidden)]
    fn into_words(self) -> String;

    #[doc(hidden)]
    fn into_words_if_any(self) -> Option<String> {
        Some(self.into_words())
    }

    #[doc(hidden)]
    fn read<R>(self, read: impl FnOnce(&str) -> R) -> R {
        read(&self.into_words())
    }

    #[doc(hidden)]
    fn write_words(&self, text: &mut String);
}

impl Words for String {
    fn into_words(self) -> String {
        self
    }

    fn write_words(&self, text: &mut String) {
        text.push_str(self);
    }
}

impl<T: Words> Words for Option<T> {
    const MAY_BE_NONE: bool = true;

    fn into_words(self) -> String {
        self.map(T::into_words).unwrap_or_default()
    }

    fn into_words_if_any(self) -> Option<String> {
        self.and_then(T::into_words_if_any)
    }

    fn read<R>(self, read: impl FnOnce(&str) -> R) -> R {
        match self {
            Some(words) => words.read(read),
            None => read(""),
        }
    }

    fn write_words(&self, text: &mut String) {
        if let Some(words) = self {
            words.write_words(text);
        }
    }
}

macro_rules! texts {
    ($($kind:ty),*) => {
        $(impl Words for $kind {
            fn into_words(self) -> String {
                self.to_string()
            }

            fn read<R>(self, read: impl FnOnce(&str) -> R) -> R {
                read(&self)
            }

            fn write_words(&self, text: &mut String) {
                text.push_str(self);
            }
        })*
    };
}

macro_rules! numbers {
    ($($kind:ty),*) => {
        $(impl Words for $kind {
            fn into_words(self) -> String {
                self.to_string()
            }

            fn write_words(&self, text: &mut String) {
                write_plainly(&self.to_string(), text);
            }
        })*
    };
}

texts!(
    &str,
    &&str,
    &String,
    Cow<'_, str>,
    Box<str>,
    Rc<str>,
    Arc<str>
);
numbers!(
    char, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64
);
