use aratu::prelude::*;

const BOATS: [&str; 5] = ["Albatross", "Barnacle", "Curlew", "Dipper", "Egret"];

pub(crate) fn sample() -> Element {
    let words = signal(String::new());
    let found = memo(move || {
        let words = words.with(|words| words.trim().to_lowercase());
        let is_found = |boat: &&str| boat.to_lowercase().contains(&words);
        BOATS.into_iter().filter(is_found).collect::<Vec<_>>()
    });
    let boats = move |is_empty| {
        if is_empty {
            empty_state("No such boat")
                .message("Try other words.")
                .into()
        } else {
            scroll().each_value(move || found.get(), |boat| list_row(boat).into())
        }
    };
    column()
        .height(320.0)
        .gap(8.0)
        .child(search_field(words).placeholder("Search boats"))
        .child(one_of(move || found.with(Vec::is_empty), boats).flex(1.0))
}
