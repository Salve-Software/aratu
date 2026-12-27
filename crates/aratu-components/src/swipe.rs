//! Rows that show actions beside their content when they are dragged to a side.

mod gesture;
mod shown;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::{
    Element, Icon, Ignorable, IntoProp, IntoText, PanAxis, Rgba, column, effect, memo, show, signal,
};

use crate::theme;
use gesture::Swipe;

/// An action that is being described, for a side of a `swipeable`.
#[must_use]
pub struct SwipeAction {
    name: Rc<dyn Fn() -> String>,
    icon: Option<Icon>,
    color: Rc<dyn Fn() -> Rgba>,
    is_destructive: bool,
    run: Rc<dyn Fn()>,
}

/// Something that a swipe on a row offers. Screen readers offer it by its name.
pub fn swipe_action<Kind, R: Ignorable>(
    name: impl IntoText<Kind>,
    run: impl Fn() -> R + 'static,
) -> SwipeAction {
    SwipeAction {
        name: name.into_text_reader().into(),
        icon: None,
        color: Rc::new(theme::accent),
        is_destructive: false,
        run: Rc::new(move || {
            run();
        }),
    }
}

impl SwipeAction {
    /// Shows an icon above the name.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Fills the action with a color instead of the accent of the theme.
    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.color = color.into_reader().into();
        self
    }

    /// For an action that takes the row away. A long swipe slides the row out with it.
    pub fn destructive(mut self) -> Self {
        self.is_destructive = true;
        self.color(theme::danger)
    }
}

/// A row with actions that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Swipeable {
    content: Element,
    leading: Vec<SwipeAction>,
    trailing: Vec<SwipeAction>,
    only_taps: bool,
    item: Option<Box<dyn Fn()>>,
}

/// Content that a drag to a side moves away from the actions there. A drag over most of its width
/// does the first action of the side.
pub fn swipeable(content: impl Into<Element>) -> Swipeable {
    Swipeable {
        content: content.into(),
        leading: Vec::new(),
        trailing: Vec::new(),
        only_taps: false,
        item: None,
    }
}

impl Swipeable {
    /// Adds an action at the start of the row, for a swipe to the right. The first is at the edge.
    pub fn leading(mut self, action: SwipeAction) -> Self {
        self.leading.push(action);
        self
    }

    /// Adds an action at the end of the row, for a swipe to the left. The first is at the edge.
    pub fn trailing(mut self, action: SwipeAction) -> Self {
        self.trailing.push(action);
        self
    }

    /// Leaves every action to a tap, also after a long drag.
    pub fn only_taps(mut self) -> Self {
        self.only_taps = true;
        self
    }

    /// Tells which item the row shows. It closes at once when a list uses it for another one.
    pub fn item<K: PartialEq + 'static>(mut self, item: impl Fn() -> K + 'static) -> Self {
        let item = memo(item);
        self.item = Some(Box::new(move || item.with(|_| ())));
        self
    }
}

impl From<Swipeable> for Element {
    #[track_caller]
    fn from(swipeable: Swipeable) -> Self {
        let sides = [swipeable.leading, swipeable.trailing];
        let ways = match [sides[0].is_empty(), sides[1].is_empty()] {
            [true, true] => return swipeable.content,
            [false, true] => PanAxis::Right,
            [true, false] => PanAxis::Left,
            [false, false] => PanAxis::Horizontal,
        };
        let names = sides.iter().flatten();
        let names: Vec<_> = names
            .map(|action| (Rc::clone(&action.name), Rc::clone(&action.run)))
            .collect();
        let swipe = Rc::new(Swipe {
            sides,
            only_taps: swipeable.only_taps,
            offset: signal(0.0),
            is_far: signal(false),
            is_leaving: signal(false),
            grabbed: Cell::new(None),
        });
        if let Some(item) = swipeable.item {
            let swipe = Rc::clone(&swipe);
            effect(move || {
                item();
                swipe.reset();
            });
        }
        let offset = swipe.offset;
        let dragged = Rc::clone(&swipe);
        let element = column().around_row(&swipeable.content);
        let content = column()
            .grow(1.0)
            .offset(move || [offset.get(), 0.0])
            .on_pan(ways, move |pan| dragged.drag(pan))
            .child(swipeable.content.grow(1.0));
        let is_moved = move || offset.get() != 0.0;
        let actions = show(is_moved, move || Rc::clone(&swipe).actions());
        let element = element
            .clip()
            .child(content)
            .child(actions.absolute().inset(0.0));
        names.into_iter().fold(element, |element, (name, run)| {
            element.accessibility_action(move || name(), move || run())
        })
    }
}
