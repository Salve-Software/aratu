//! The list of messages.

use std::collections::HashSet;

use aratu_ui::{
    Element, Insets, Role, Signal, column, context, list, row, safe_area, signal, text,
};

use crate::widgets::{avatar, separator, side_insets};
use crate::{
    ACCENT, BACKGROUND, BAR_COLOR, LINE_COLOR, MESSAGE_COUNT, MUTED_COLOR, Mailbox, Screen,
    Screens, TITLE_COLOR, content, toggle,
};

const ROW_HEIGHT: f32 = 88.0;

pub(crate) fn screen(screens: Screens) -> Element {
    let mailbox: Mailbox = *context().expect("the app provides the mailbox");
    let messages = list(MESSAGE_COUNT, ROW_HEIGHT, move |index| {
        message_row(screens, mailbox.read, index)
    });
    column()
        .fill()
        .background(BACKGROUND)
        .child(header(mailbox))
        .child(separator())
        .child(
            messages
                .grow(1.0)
                .shrink(1.0)
                .position(mailbox.inbox_position)
                .scroll_indicator(MUTED_COLOR),
        )
}

fn header(mailbox: Mailbox) -> Element {
    let unread = move || MESSAGE_COUNT - mailbox.read.with(HashSet::len);
    let title = text("Inbox")
        .font_size(32.0)
        .bold()
        .color(TITLE_COLOR)
        .accessibility_role(Role::Header);
    let count = text(move || format!("{} unread", unread()))
        .font_size(14.0)
        .color(MUTED_COLOR);
    column()
        .background(BAR_COLOR)
        .padding_edges(|| {
            side_insets(16.0) + Insets::top(safe_area().top + 16.0) + Insets::bottom(12.0)
        })
        .gap(2.0)
        .child(title)
        .child(count)
}

fn message_row(screens: Screens, read: Signal<HashSet<usize>>, index: Signal<usize>) -> Element {
    let is_pressed = signal(false);
    let is_read = move || read.with(|read| read.contains(&index.get()));
    let content = row()
        .grow(1.0)
        .gap(12.0)
        .padding_edges(|| side_insets(12.0) + Insets::vertical(12.0))
        .child(avatar(move || index.get()))
        .child(summary(index, is_read));
    column()
        .height(ROW_HEIGHT)
        .background(move || {
            if is_pressed.get() {
                LINE_COLOR
            } else {
                BACKGROUND
            }
        })
        .on_press(move |pressed| is_pressed.set(pressed))
        .on_long_press(move || toggle(read, index.get_untracked()))
        .on_tap(move || {
            let index = index.get_untracked();
            read.update(|read| {
                read.insert(index);
            });
            screens.push(Screen::Message(index));
        })
        .child(content)
        .child(separator())
}

fn summary(index: Signal<usize>, is_read: impl Fn() -> bool + 'static) -> Element {
    let unread_dot = row()
        .size(8.0, 8.0)
        .radius(4.0)
        .background(ACCENT)
        .hidden(is_read);
    let sender = text(move || content::sender(index.get()).to_owned())
        .font_size(16.0)
        .bold()
        .color(TITLE_COLOR);
    let time = text(move || content::time(index.get()).to_owned())
        .font_size(13.0)
        .color(MUTED_COLOR);
    let subject = text(move || content::subject(index.get()).to_owned())
        .font_size(14.0)
        .max_lines(1)
        .color(TITLE_COLOR);
    let preview = text(move || content::preview(index.get()).to_owned())
        .font_size(14.0)
        .max_lines(1)
        .color(MUTED_COLOR);
    let first_line = row()
        .gap(6.0)
        .center()
        .child(unread_dot)
        .child(sender)
        .child(row().grow(1.0))
        .child(time);
    column()
        .grow(1.0)
        .shrink(1.0)
        .gap(2.0)
        .child(first_line)
        .child(subject)
        .child(preview)
}
