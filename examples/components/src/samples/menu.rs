use aratu::prelude::*;

const MORE: Icon = Icon::new(include_str!("../../icons/more.svg"));
const SHARE: Icon = Icon::new(include_str!("../../icons/share.svg"));
const DELETE: Icon = Icon::new(include_str!("../../icons/delete.svg"));
const ORDERS: [&str; 2] = ["By name", "By date"];

pub(crate) fn sample() -> Element {
    let (is_open, anchor, order) = (signal(false), element_ref(), signal(0));
    let orders = (0..ORDERS.len()).map(move |at| {
        let choose = move || order.set(at);
        menu_item(ORDERS[at], choose).checked(move || order.get() == at)
    });
    let options = menu(is_open, anchor).items(orders).separator().items([
        menu_item("Share", || {}).icon(SHARE),
        menu_item("Delete", || {}).icon(DELETE).danger(),
    ]);
    row()
        .center()
        .child(body(move || ORDERS[order.get()]).flex(1.0))
        .child(icon_button(MORE, "More", move || is_open.set(true)).reference(anchor))
        .child(options)
}
