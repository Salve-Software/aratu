use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let selected = saved("tab", 0);
    let screen = |text: &'static str| move || column().fill().center().child(body(text));
    let tabs = tab_view(selected)
        .tab(icons::LIST, "Notes", screen("The notes"))
        .tab(icons::SETTINGS, "Settings", screen("The settings"));
    column().height(240.0).child(tabs)
}
