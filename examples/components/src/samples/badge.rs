use aratu::prelude::*;

const BELL: Icon = Icon::new(include_str!("../../icons/bell.svg"));

pub(crate) fn sample() -> Element {
    let unread = signal(3);
    let read_all = move || unread.set(0);
    let more = button("One more").on_tap(move || unread.update(|unread| *unread += 1));
    let bar = row()
        .align(Align::Center)
        .child(column().flex(1.0).align(Align::Start).child(more.small()))
        .child(badge(unread).on(icon_button(BELL, "Notifications", read_all)));
    column()
        .child(bar)
        .child(list_row("Inbox").badge(unread).chevron().on_tap(read_all))
        .child(separator())
        .child(list_row("News").trailing(badge_dot(move || unread.get() > 0)))
}
