//! The first screen: what is left to buy.

use aratu::components::{caption, icon_button, list_row, page, text_field};
use aratu::{Element, Icon, Signal, Stack, column, list_of, memo, signal};

use crate::store::{self, Item};
use crate::{Screen, item};

const SETTINGS: Icon = Icon::new(include_str!("../icons/settings.svg"));
const EDIT: Icon = Icon::new(include_str!("../icons/edit.svg"));

pub(crate) fn screen(screens: Stack<Screen>) -> Element {
    let open_settings = move || screens.push(Screen::Settings);
    let items = list_of(
        visible_items,
        |item| item.id,
        move |item| item_row(item, screens),
    );
    page("Shopping")
        .action(SETTINGS, "Settings", open_settings)
        .filled_by(column().child(header()).child(items.flex(1.0)))
        .into()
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

fn item_row(item: Signal<Item>, screens: Stack<Screen>) -> Element {
    let id = item.get_untracked().id;
    let edit = icon_button(EDIT, "Edit", move || screens.push(Screen::Item(id)));
    let row = list_row(move || item::title_of(&item.get()))
        .trailing(edit)
        .on_tap(move || store::edit(id, |item| item.is_bought = !item.is_bought));
    Element::from(row)
        .opacity(move || if item.get().is_bought { 0.4 } else { 1.0 })
        .accessibility_checked(move || item.get().is_bought)
}
