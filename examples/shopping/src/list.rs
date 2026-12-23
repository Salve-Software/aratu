//! The first screen: what is left to buy.

use aratu::components::{caption, icon_button, list_row, nav_bar, text_field};
use aratu::{Element, Icon, Insets, Stack, column, memo, safe_area, scroll, signal};

use crate::store::{self, Item};
use crate::{Screen, item};

const SETTINGS: Icon = Icon::new(include_str!("../icons/settings.svg"));
const EDIT: Icon = Icon::new(include_str!("../icons/edit.svg"));

pub(crate) fn screen(screens: Stack<Screen>) -> Element {
    let bar =
        nav_bar("Shopping").action(SETTINGS, "Settings", move || screens.push(Screen::Settings));
    let items = scroll()
        .flex(1.0)
        .padding_edges(|| Insets {
            top: 0.0,
            ..safe_area()
        })
        .each(
            visible_items,
            |item| item.id,
            move |item| row(item.id, screens),
        );
    column().fill().child(bar).child(header()).child(items)
}

fn header() -> Element {
    let name = signal(String::new());
    let left =
        memo(|| store::items().with(|items| items.iter().filter(|item| !item.is_bought).count()));
    let field = text_field(name)
        .placeholder("Add an item")
        .on_submit(move |text| {
            if !text.trim().is_empty() {
                store::add(text.trim());
                name.set(String::new());
            }
        });
    column()
        .shrink(0.0)
        .padding(16.0)
        .gap(10.0)
        .child(field)
        .child(caption(move || format!("{} to buy", left.get())))
}

fn visible_items() -> Vec<Item> {
    let mut items = store::items().get();
    if store::hides_bought().get() {
        items.retain(|item| !item.is_bought);
    }
    items
}

fn row(id: u64, screens: Stack<Screen>) -> Element {
    let item = memo(move || store::find(id).unwrap_or_default());
    let edit = icon_button(EDIT, "Edit", move || screens.push(Screen::Item(id)));
    let row = list_row(move || item::title_of(&item.get()))
        .trailing(edit)
        .on_tap(move || store::edit(id, |item| item.is_bought = !item.is_bought));
    Element::from(row)
        .opacity(move || if item.get().is_bought { 0.4 } else { 1.0 })
        .accessibility_checked(move || item.get().is_bought)
}
