//! A menu next to the element that opened it, or where a long press is.

pub(crate) mod item;
mod place;

use std::rc::Rc;

use aratu_ui::{
    Element, ElementRef, Haptic, Icon, Ignorable, Insets, Rect, Rgba, Shadow, Signal, Spring,
    TapPosition, column, effect, element_ref, haptic, memo, on_back, overlay,
    prefers_reduced_motion, scroll, signal, spring, text_scale, untrack, window_size,
};

use crate::lists::{card_radius, separator};
use crate::theme;
use item::{MenuItem, ROW_HEIGHT, menu_item};
use place::{Anchor, WIDTH, placed, width};

const AROUND_LINE: f32 = 6.0;
const HELD_OPACITY: f32 = 0.07;
const MOTION: Spring = Spring::new(5.0, 0.9);

enum Entry {
    Item(MenuItem),
    Separator,
}

enum Opens {
    Beside(ElementRef, Signal<bool>),
    ByLongPress(Element),
}

struct Panel {
    is_open: Signal<bool>,
    shown: Signal<f32>,
    anchor: Rc<dyn Fn() -> Anchor>,
    entries: Vec<Entry>,
}

/// A menu that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Menu {
    opens: Opens,
    entries: Vec<Entry>,
}

/// A menu over the app while `is_open` is true, next to the element that `anchor` refers to. Any of
/// its items closes it.
pub fn menu(is_open: Signal<bool>, anchor: ElementRef) -> Menu {
    Menu {
        opens: Opens::Beside(anchor, is_open),
        entries: Vec::new(),
    }
}

/// Content with a menu that a long press opens, where the finger is. A screen reader offers the
/// items by their names.
pub fn context_menu(content: impl Into<Element>) -> Menu {
    Menu {
        opens: Opens::ByLongPress(content.into()),
        entries: Vec::new(),
    }
}

impl Menu {
    pub fn item<R: Ignorable>(
        self,
        label: impl Into<String>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.items([menu_item(label.into(), on_tap)])
    }

    pub fn item_with_icon<R: Ignorable>(
        self,
        icon: Icon,
        label: impl Into<String>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.items([menu_item(label.into(), on_tap).icon(icon)])
    }

    /// Adds an item that deletes something, in the color for that.
    pub fn danger_item<R: Ignorable>(
        self,
        label: impl Into<String>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.items([menu_item(label.into(), on_tap).danger()])
    }

    /// Adds items made by `menu_item`, which can have an icon, a check, and be disabled.
    pub fn items(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.entries.extend(items.into_iter().map(Entry::Item));
        self
    }

    /// Draws a line between the items before it and those after it.
    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }
}

impl From<Menu> for Element {
    #[track_caller]
    fn from(menu: Menu) -> Self {
        match menu.opens {
            Opens::Beside(anchor, is_open) => {
                let frame = move || Anchor::Element(anchor.frame().unwrap_or_default());
                Panel::new(is_open, frame, menu.entries).over_app()
            }
            Opens::ByLongPress(content) => with_menu_of(content, menu.entries),
        }
    }
}

fn with_menu_of(content: Element, entries: Vec<Entry>) -> Element {
    let (is_open, held) = (signal(false), element_ref());
    let finger = signal([0.0; 2]);
    let open = move |TapPosition { about, .. }| {
        let Rect { x, y, w, h } = held.frame().unwrap_or_default();
        finger.set([x + w / 2.0 + about[0], y + h / 2.0 + about[1]]);
        haptic(Haptic::Medium);
        is_open.set(true);
    };
    let items = entries.iter().filter_map(|entry| match entry {
        Entry::Item(item) => Some(item),
        Entry::Separator => None,
    });
    let whole = column().around_row(&content);
    let whole = items.fold(whole, |element, item| item.offer_by_name(element));
    let panel = Panel::new(
        is_open,
        move || Anchor::Finger(finger.get_untracked()),
        entries,
    );
    let shown = panel.shown;
    whole
        .radius(card_radius())
        .background(move || theme::text().with_opacity(shown.get() * HELD_OPACITY))
        .reference(held)
        .on_long_press_at(open)
        .on_held_pan(|_| ())
        .child(content.grow(1.0))
        .child(panel.over_app())
}

impl Panel {
    fn new(
        is_open: Signal<bool>,
        anchor: impl Fn() -> Anchor + 'static,
        entries: Vec<Entry>,
    ) -> Self {
        let shown = signal(0.0);
        effect(move || {
            let target = if is_open.get() { 1.0 } else { 0.0 };
            if untrack(|| shown.get()) != target {
                spring(shown, target, MOTION);
            }
        });
        Self {
            is_open,
            shown,
            anchor: Rc::new(anchor),
            entries,
        }
    }

    #[track_caller]
    fn over_app(self) -> Element {
        let (is_open, shown) = (self.is_open, self.shown);
        let is_mounted = memo(move || is_open.get() || shown.get() > 0.0);
        overlay(move || is_mounted.get(), move || self.open())
    }

    fn open(&self) -> Element {
        let (is_open, shown) = (self.is_open, self.shown);
        on_back(move || is_open.get(), move || is_open.set(false));
        let opened_in = untrack(window_size);
        effect(move || {
            if window_size() != opened_in {
                is_open.set(false);
            }
        });
        let outside = column()
            .absolute()
            .inset(0.0)
            .on_tap(move || is_open.set(false))
            .accessibility_hidden();
        let content = signal([WIDTH, self.likely_height()]);
        let (anchor, laid_out) = self.find_anchor();
        let place = move || placed(anchor.get(), content.get()[1] + 2.0);
        let radius = theme::radius() + 2.0;
        let panel = column()
            .width(width)
            .max_height(move || place().room)
            .radius(radius)
            .background(theme::surface)
            .border(1.0, theme::border)
            .shadow(Shadow {
                color: Rgba::new(0, 0, 0, 45),
                blur: 24.0,
                offset: [0.0, 6.0],
                spread: 0.0,
            })
            .opacity(move || shown.get().clamp(0.0, 1.0))
            .child(
                scroll()
                    .radius(radius)
                    .child(column().children(self.rows()).measure(content)),
            );
        let panel = if untrack(prefers_reduced_motion) {
            panel
        } else {
            panel.scale(move || 0.9 + 0.1 * shown.get())
        };
        column()
            .absolute()
            .inset(0.0)
            .measure(laid_out)
            .accessibility_modal()
            .child(outside)
            .child(
                panel
                    .absolute()
                    .left(move || place().x)
                    .top(move || place().y),
            )
    }

    // What opens with the screen has no place before the first layout, which tells the second signal.
    fn find_anchor(&self) -> (Signal<Anchor>, Signal<[f32; 2]>) {
        let nowhere = Anchor::Element(Rect::default());
        let (found, laid_out) = (signal(nowhere), signal([0.0; 2]));
        let find = Rc::clone(&self.anchor);
        effect(move || {
            laid_out.get();
            if found.get_untracked() == nowhere {
                found.set(find());
            }
        });
        (found, laid_out)
    }

    fn likely_height(&self) -> f32 {
        let heights = self.entries.iter().map(|entry| match entry {
            Entry::Item(_) => ROW_HEIGHT * untrack(text_scale),
            Entry::Separator => 2.0 * AROUND_LINE + 1.0,
        });
        heights.sum()
    }

    // A line is between two items, so one at an end or after another line is left out.
    fn rows(&self) -> Vec<Element> {
        let has_checks = self.entries.iter().any(|entry| match entry {
            Entry::Item(item) => item.has_check(),
            Entry::Separator => false,
        });
        let (mut rows, mut is_after_line) = (Vec::new(), false);
        for entry in &self.entries {
            match entry {
                Entry::Item(item) => {
                    if is_after_line && !rows.is_empty() {
                        let line = column().shrink(0.0).child(separator());
                        rows.push(line.padding_edges(Insets::vertical(AROUND_LINE)));
                    }
                    is_after_line = false;
                    rows.push(item.row(self.is_open, has_checks));
                }
                Entry::Separator => is_after_line = true,
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, row};

    use super::*;
    use crate::button::icon_button;

    fn app(top: f32, edited: Signal<u32>) -> Headless {
        Headless::new(400.0, 800.0, 1.0, move || {
            let (is_open, anchor) = (signal(false), element_ref());
            let more = icon_button(Icon::new(""), "More", move || is_open.set(true));
            let options = menu(is_open, anchor)
                .item("Edit", move || edited.update(|edited| *edited += 1))
                .danger_item("Delete", || {});
            column()
                .fill()
                .child(row().height(top).shrink(0.0))
                .child(row().child(row().flex(1.0)).child(more.reference(anchor)))
                .child(options)
        })
    }

    #[test]
    fn a_menu_opens_under_its_button_and_an_item_closes_it() {
        let edited = signal(0);
        let mut app = app(100.0, edited);
        app.tap("More");
        app.settle();
        assert_eq!(app.read(), ["Edit", "Delete"]);
        let [x, y, width, _] = app.find("Edit").expect("an item").frame;
        assert!((150.0..160.0).contains(&y), "{y}");
        assert!(x + width <= 400.0 - 12.0 + 1.0);
        app.tap("Edit");
        app.settle();
        assert_eq!((edited.get(), app.read()), (1, vec!["More".to_owned()]));
    }

    #[test]
    fn a_menu_with_no_room_under_its_button_opens_over_it() {
        let mut app = app(740.0, signal(0));
        app.tap("More");
        app.settle();
        let [_, y, _, height] = app.find("Delete").expect("an item").frame;
        assert!(y + height <= 740.0, "{y}");
    }
}
