//! What a chart takes from an item: where it is from left to right, and how much there is.

use std::rc::Rc;

use aratu_ui::{Date, Moment};

/// Where an item is from left to right: a `Date`, a `Moment`, a number, or a name in the order of the
/// items.
#[diagnostic::on_unimplemented(
    message = "a chart does not know where `{Self}` is from left to right",
    label = "this is a `Date`, a `Moment`, a number or a name",
    note = "for anything else give its name: `chart(items, |item| item.kind.to_string())`"
)]
pub trait Along {
    #[doc(hidden)]
    fn spot(self) -> Spot;
}

#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Day(Date),
    Moment(Moment),
    Number(f64),
    Name(Rc<str>),
}

/// How much there is of something: a number, or an `Option` of one where some are missing.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not how much there is of something",
    label = "this is a number, or an `Option` of one"
)]
pub trait Measured {
    #[doc(hidden)]
    fn read(self) -> f64;
}

impl Along for Date {
    fn spot(self) -> Spot {
        Spot::Day(self)
    }
}

impl Along for Moment {
    fn spot(self) -> Spot {
        Spot::Moment(self)
    }
}

impl Along for String {
    fn spot(self) -> Spot {
        Spot::Name(self.into())
    }
}

impl Along for &str {
    fn spot(self) -> Spot {
        Spot::Name(self.into())
    }
}

macro_rules! numbers {
    ($($kind:ty),*) => {
        $(
            impl Along for $kind {
                fn spot(self) -> Spot {
                    Spot::Number(self as f64)
                }
            }

            impl Measured for $kind {
                fn read(self) -> f64 {
                    self as f64
                }
            }
        )*
    };
}

numbers!(f32, f64, i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl<T: Measured> Measured for Option<T> {
    fn read(self) -> f64 {
        self.map_or(f64::NAN, Measured::read)
    }
}
