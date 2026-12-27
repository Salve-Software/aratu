use aratu::prelude::*;

const EDIT: Icon = Icon::new(include_str!("../../icons/edit.svg"));
const DELETE: Icon = Icon::new(include_str!("../../icons/delete.svg"));

pub(crate) fn sample() -> Element {
    let boats = signal(vec!["Albatross", "Barnacle", "Curlew"]);
    let boat = move |name| {
        let delete = move || boats.update(|boats| boats.retain(|boat| *boat != name));
        let row = list_row(name).subtitle("Hold it to see what it can do");
        context_menu(row)
            .items([menu_item("Rename", || {}).icon(EDIT)])
            .separator()
            .items([menu_item("Delete", delete).icon(DELETE).danger()])
            .into()
    };
    column()
        .min_height(180.0)
        .each_value(move || boats.get(), boat)
}
