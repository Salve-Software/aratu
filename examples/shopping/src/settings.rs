//! Settings, and a list imported from an address.

use aratu::net::Result;
use aratu::prelude::*;

use crate::{store, words};

pub(crate) fn screen() -> Element {
    let general = card()
        .padding(0.0)
        .child(list_row(words::hide_what_is_bought()).switch(store::hides_bought()));
    page(words::settings())
        .child(general)
        .child(import_card())
        .into()
}

fn import_card() -> Element {
    let (address, is_loading) = (signal(String::new()), signal(false));
    let result = signal(words::a_list_of_names().to_owned());
    let load = move || {
        is_loading.set(true);
        spawn(async move {
            result.set(match import(address.get_untracked()).await {
                Ok(count) => words::items_added(count),
                Err(error) => error.to_string(),
            });
            is_loading.set(false);
        });
    };
    let field = text_field(address)
        .label(words::import_a_list())
        .placeholder("https://")
        .keyboard(Keyboard::Url);
    card()
        .child(field)
        .child(caption(result))
        .child(button(words::import()).busy(is_loading).on_tap(load))
}

async fn import(address: String) -> Result<usize> {
    let names: Vec<String> = fetch(address).await?.ok()?.json()?;
    for name in &names {
        store::add(name);
    }
    Ok(names.len())
}
