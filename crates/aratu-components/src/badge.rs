//! How many there are of something new, or that there is something.

mod corner;

use std::rc::Rc;

use aratu_ui::{
    Element, HitTest, Insets, IntoProp, IntoText, Phrase, Rgba, Signal, Spring, Transition, Weight,
    effect, row, show, signal, text, text_scale,
};

use crate::fixed::is_fixed;
use crate::theme;
use corner::OnCorner;

const HEIGHT: f32 = 18.0;
const DOT: f32 = 10.0;
const MOST: f64 = 99.0;
const ROUND: f32 = 100.0;
const COUNT_INSIDE: f32 = 2.2;
const DOT_INSIDE: f32 = 3.5;
pub(crate) const MOTION: Spring = Spring::new(5.0, 0.8);

type Read<T> = Rc<dyn Fn() -> T>;

/// A badge that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Badge {
    says: Says,
    color: Read<Rgba>,
    label: Option<Read<String>>,
    pub(crate) is_fixed: bool,
    is_on_corner: bool,
}

#[derive(Clone)]
enum Says {
    Count(Read<String>),
    Something(Read<bool>),
}

/// A count on a spot of color, for what is new. It is not there for 0, and says "99+" for more than
/// that. A word, such as "New", is shown as it is.
pub fn badge<Kind: 'static>(count: impl IntoText<Kind>) -> Badge {
    Badge {
        says: Says::Count(count.into_text_reader().into()),
        color: Rc::new(theme::danger),
        label: None,
        is_fixed: is_fixed::<Kind>(),
        is_on_corner: false,
    }
}

/// A dot while `is_there` is true, for what is new and has no count.
pub fn badge_dot<Kind: 'static>(is_there: impl IntoProp<bool, Kind>) -> Badge {
    Badge {
        says: Says::Something(is_there.into_reader().into()),
        color: Rc::new(theme::danger),
        label: None,
        is_fixed: is_fixed::<Kind>(),
        is_on_corner: false,
    }
}

impl Badge {
    /// Fills it with another color than the one for danger.
    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.color = color.into_reader().into();
        self
    }

    /// Says what it means for assistive technologies, as in "3 unread messages" or "Online". Without
    /// it they read the count, and "New" for a dot.
    pub fn label<Kind>(mut self, label: impl IntoText<Kind>) -> Self {
        self.label = Some(label.into_text_reader().into());
        self
    }

    /// Puts it on the upper corner of an element, such as an `icon_button`, an `icon` or an `avatar`.
    /// A screen reader says it with the name of that.
    #[track_caller]
    pub fn on(mut self, element: impl Into<Element>) -> Element {
        self.is_on_corner = true;
        let inside = match &self.says {
            Says::Count(_) => COUNT_INSIDE,
            Says::Something(_) => DOT_INSIDE,
        };
        let element = element.into().accessibility_value(self.words());
        let badge = Element::from(self)
            .top(0.0)
            .hit_test(HitTest::Nothing)
            .accessibility_hidden();
        row()
            .shrink(0.0)
            .arrange(Rc::new(OnCorner { inside }))
            .child(element)
            .child(badge)
    }

    // It is a count of 0 that cannot change, as that of most rows in a list.
    pub(crate) fn is_nothing(&self) -> bool {
        self.is_fixed && self.words()().is_none()
    }

    fn words(&self) -> impl Fn() -> Option<String> + 'static {
        let (says, label) = (self.says.clone(), self.label.clone());
        move || {
            let own = match &says {
                Says::Count(count) => shown(&count()).map(|_| count()),
                Says::Something(is_there) => is_there().then(|| Phrase::New.text().to_owned()),
            };
            own.map(|own| label.as_ref().map_or(own, |label| label()))
        }
    }
}

impl From<Badge> for Element {
    #[track_caller]
    fn from(badge: Badge) -> Self {
        if badge.is_nothing() {
            return row().hidden(true);
        }
        let words = Rc::new(badge.words());
        let (color, is_on_corner) = (badge.color, badge.is_on_corner);
        let told = Rc::clone(&words);
        let finished = move |badge: Element| {
            let words = Rc::clone(&told);
            let badge = badge.accessibility_label(move || words().unwrap_or_default());
            if is_on_corner {
                badge.scale(corner::scale)
            } else {
                badge
            }
        };
        if badge.is_fixed {
            return finished(match badge.says {
                Says::Count(count) => pill(shown(&count()).unwrap_or_default(), &color),
                Says::Something(_) => dot(&color),
            });
        }
        let look: Box<dyn Fn() -> Element> = match &badge.says {
            Says::Count(count) => {
                let last = last_of(count);
                Box::new(move || pill(last, &color))
            }
            Says::Something(_) => Box::new(move || dot(&color)),
        };
        let come = Transition::fade().scale(0.3).spring(MOTION);
        let is_there = move || words().is_some();
        show(is_there, move || finished(look()).transition(come)).shrink(0.0)
    }
}

fn shown(count: &str) -> Option<String> {
    match count.trim().parse::<f64>() {
        Ok(number) if number > MOST => Some(format!("{MOST}+")),
        Ok(number) if number > 0.0 => Some(count.to_owned()),
        Err(_) if !count.is_empty() => Some(count.to_owned()),
        _ => None,
    }
}

// It goes on saying the last count while it leaves.
fn last_of(count: &Read<String>) -> Signal<String> {
    let last = signal(String::new());
    let count = Rc::clone(count);
    effect(move || {
        if let Some(count) = shown(&count()) {
            last.set(count);
        }
    });
    last
}

fn pill<Kind>(words: impl IntoText<Kind>, color: &Read<Rgba>) -> Element {
    let [ground, under] = [(); 2].map(|()| Rc::clone(color));
    let height = || HEIGHT * text_scale();
    let words = text(words)
        .font_size(12.0)
        .weight(Weight::SEMIBOLD)
        .color(move || theme::readable_on(under()))
        .tabular_figures()
        .max_lines(1);
    row()
        .height(height)
        .min_width(height)
        .shrink(0.0)
        .center()
        .radius(ROUND)
        .padding_edges(Insets::horizontal(5.0))
        .background(move || ground())
        .child(words)
}

fn dot(color: &Read<Rgba>) -> Element {
    let color = Rc::clone(color);
    let size = || DOT * text_scale();
    row()
        .width(size)
        .height(size)
        .shrink(0.0)
        .radius(ROUND)
        .background(move || color())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_is_shown_up_to_ninety_nine() {
        let expected = [
            ("0", None),
            ("-1", None),
            ("", None),
            ("1", Some("1")),
            ("99", Some("99")),
            ("100", Some("99+")),
            ("12345", Some("99+")),
            ("New", Some("New")),
        ];
        for (count, text) in expected {
            assert_eq!(shown(count).as_deref(), text, "{count:?}");
        }
    }
}
