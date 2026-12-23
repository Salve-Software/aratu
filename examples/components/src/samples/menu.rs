use aratu::components::{icon_button, menu};
use aratu::{Element, Icon, Justify, element_ref, row, signal};

const MORE: Icon = Icon::new(include_str!("../../icons/more.svg"));
const SHARE: Icon = Icon::new(include_str!("../../icons/share.svg"));
const EDIT: Icon = Icon::new(include_str!("../../icons/edit.svg"));

pub(crate) fn sample() -> Element {
    let is_open = signal(false);
    let anchor = element_ref();
    let options = menu(is_open, anchor)
        .item_with_icon(SHARE, "Share", || {})
        .item_with_icon(EDIT, "Rename", || {})
        .danger_item("Delete", || {});
    row()
        .justify(Justify::End)
        .child(icon_button(MORE, "More", move || is_open.set(true)).reference(anchor))
        .child(options)
}
