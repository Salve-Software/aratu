use aratu::components::{body, tab_view};
use aratu::{Element, Icon, column, signal};

const LIST: Icon = Icon::new(include_str!("../../icons/form.svg"));
const SETTINGS: Icon = Icon::new(include_str!("../../icons/settings.svg"));

pub(crate) fn sample() -> Element {
    let selected = signal(0);
    let screen = |text: &'static str| move || column().fill().center().child(body(text));
    let tabs = tab_view(selected)
        .tab(LIST, "Notes", screen("The notes"))
        .tab(SETTINGS, "Settings", screen("The settings"));
    column().height(240.0).child(tabs)
}
