//! A menu next to the element that opened it.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, ElementRef, Icon, Ignorable, Insets, Rect, Rgba, Shadow, Signal, Spring, column,
    effect, icon, memo, on_back, overlay, row, scroll, signal, spring, text_scale, untrack,
    window_safe_area, window_size,
};

use crate::button::show_press;
use crate::text::body;
use crate::theme;

const WIDTH: f32 = 230.0;
const ROW_HEIGHT: f32 = 46.0;
const MARGIN: f32 = 12.0;
const GAP: f32 = 6.0;
const MOTION: Spring = Spring::new(5.0, 0.9);

struct Item {
    label: String,
    icon: Option<Icon>,
    is_danger: bool,
    on_tap: Rc<RefCell<dyn FnMut()>>,
}

/// A menu that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Menu {
    is_open: Signal<bool>,
    anchor: ElementRef,
    items: Rc<Vec<Item>>,
}

/// A menu over the app while `is_open` is true, next to the element that `anchor` refers to. Any of
/// its items closes it.
pub fn menu(is_open: Signal<bool>, anchor: ElementRef) -> Menu {
    Menu {
        is_open,
        anchor,
        items: Rc::default(),
    }
}

impl Menu {
    pub fn item<R: Ignorable>(
        self,
        label: impl Into<String>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.add(label.into(), None, false, on_tap)
    }

    pub fn item_with_icon<R: Ignorable>(
        self,
        icon: Icon,
        label: impl Into<String>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.add(label.into(), Some(icon), false, on_tap)
    }

    /// Adds an item that deletes something, in the color for that.
    pub fn danger_item<R: Ignorable>(
        self,
        label: impl Into<String>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.add(label.into(), None, true, on_tap)
    }

    fn add<R: Ignorable>(
        mut self,
        label: String,
        icon: Option<Icon>,
        is_danger: bool,
        mut on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        let on_tap = move || {
            on_tap();
        };
        if let Some(items) = Rc::get_mut(&mut self.items) {
            items.push(Item {
                label,
                icon,
                is_danger,
                on_tap: Rc::new(RefCell::new(on_tap)),
            });
        }
        self
    }
}

impl From<Menu> for Element {
    #[track_caller]
    fn from(menu: Menu) -> Self {
        let is_open = menu.is_open;
        let shown = signal(0.0);
        effect(move || {
            let target = if is_open.get() { 1.0 } else { 0.0 };
            if untrack(|| shown.get()) != target {
                spring(shown, target, MOTION);
            }
        });
        let is_mounted = memo(move || is_open.get() || shown.get() > 0.0);
        overlay(move || is_mounted.get(), move || open_menu(&menu, shown))
    }
}

fn open_menu(menu: &Menu, shown: Signal<f32>) -> Element {
    let is_open = menu.is_open;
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
    let rows = menu.items.iter().map(|item| menu_row(is_open, item));
    let likely = menu.items.len() as f32 * ROW_HEIGHT * untrack(text_scale);
    let content = signal([WIDTH, likely]);
    let anchor = menu.anchor.frame().unwrap_or_default();
    let place = move || placed(anchor, content.get()[1] + 2.0);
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
        .scale(move || 0.9 + 0.1 * shown.get())
        .child(
            scroll()
                .radius(radius)
                .child(column().children(rows).measure(content)),
        );
    column()
        .absolute()
        .inset(0.0)
        .accessibility_modal()
        .child(outside)
        .child(
            panel
                .absolute()
                .left(move || place().x)
                .top(move || place().y),
        )
}

struct Place {
    x: f32,
    y: f32,
    room: f32,
}

fn width() -> f32 {
    let [window, _] = window_size();
    (WIDTH * text_scale()).min(window - 2.0 * MARGIN)
}

fn placed(anchor: Rect, height: f32) -> Place {
    let ([window, bottom], area) = (window_size(), window_safe_area());
    let most = (window - width() - MARGIN).max(MARGIN);
    let x = (anchor.x + anchor.w - width()).clamp(MARGIN, most);
    let below = anchor.y + anchor.h + GAP;
    let room_below = bottom - area.bottom - MARGIN - below;
    let room_above = anchor.y - GAP - area.top - MARGIN;
    if height <= room_below || room_below >= room_above {
        return Place {
            x,
            y: below,
            room: room_below,
        };
    }
    Place {
        x,
        y: anchor.y - GAP - height.min(room_above),
        room: room_above,
    }
}

fn menu_row(is_open: Signal<bool>, item: &Item) -> Element {
    let press = signal(0.0);
    let on_tap = Rc::clone(&item.on_tap);
    let color = if item.is_danger {
        theme::danger
    } else {
        theme::text
    };
    let image = item
        .icon
        .map(|image| icon(image).font_size(20.0).color(color));
    row()
        .min_height(ROW_HEIGHT)
        .shrink(0.0)
        .center()
        .gap(12.0)
        .padding_edges(Insets::horizontal(16.0) + Insets::vertical(8.0))
        .background(move || theme::text().with_opacity(press.get() * 0.08))
        .on_press(move |is_down| show_press(press, is_down))
        .on_tap(move || {
            if is_open.get_untracked() {
                is_open.set(false);
                (on_tap.borrow_mut())();
            }
        })
        .child(body(item.label.clone()).color(color).flex(1.0))
        .children(image)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, element_ref};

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
        assert!(x + width <= 400.0 - MARGIN + 1.0);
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
