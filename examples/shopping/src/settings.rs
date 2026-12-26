//! Settings, and a list imported from an address.

use aratu::components::{button, caption, card, list_row, page, text_field};
use aratu::net::Result;
use aratu::{Element, Keyboard, fetch, signal, spawn};

use crate::store;

pub(crate) fn screen() -> Element {
    let general = card()
        .padding(0.0)
        .child(list_row("Hide what is bought").switch(store::hides_bought()));
    page("Settings").child(general).child(import_card()).into()
}

fn import_card() -> Element {
    let (address, is_loading) = (signal(String::new()), signal(false));
    let result = signal("A JSON list of names, like [\"Milk\", \"Bread\"]".to_owned());
    let load = move || {
        is_loading.set(true);
        spawn(async move {
            result.set(match import(address.get_untracked()).await {
                Ok(count) => format!("{count} items added"),
                Err(error) => error.to_string(),
            });
            is_loading.set(false);
        });
    };
    let field = text_field(address)
        .label("Import a list")
        .placeholder("https://")
        .keyboard(Keyboard::Url);
    card()
        .child(field)
        .child(caption(result))
        .child(button("Import").busy(is_loading).on_tap(load))
}

async fn import(address: String) -> Result<usize> {
    let names: Vec<String> = fetch(address).await?.ok()?.json()?;
    for name in &names {
        store::add(name);
    }
    Ok(names.len())
}
