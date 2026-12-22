//! A message, with buttons to flag it and to reply.

use aratu_ui::{Element, Icon, Insets, Role, column, context, icon, row, safe_area, scroll, text};

use crate::widgets::{avatar, button, button_label, toolbar};
use crate::{
    ACCENT, BACKGROUND, MUTED_COLOR, Mailbox, Screen, Screens, TEXT_COLOR, TITLE_COLOR, content,
    toggle,
};

const BACK: Icon = Icon::new(include_str!("../icons/back.svg"));
const FLAG: Icon = Icon::new(include_str!("../icons/flag.svg"));
const FLAGGED: Icon = Icon::new(include_str!("../icons/flagged.svg"));
const REPLY: Icon = Icon::new(include_str!("../icons/reply.svg"));

pub(crate) fn screen(screens: Screens, index: usize) -> Element {
    let back = button(
        [icon(BACK), button_label("Inbox")],
        || true,
        move || {
            screens.pop();
        },
    );
    let reply = button(
        [icon(REPLY)],
        || true,
        move || screens.push(Screen::Reply(index)),
    );
    let actions = row()
        .gap(4.0)
        .child(flag_button(index))
        .child(reply.accessibility_label("Reply"));
    let subject = text(content::subject(index))
        .font_size(26.0)
        .bold()
        .color(TITLE_COLOR)
        .accessibility_role(Role::Header);
    let paragraphs = content::body(index).map(|paragraph| {
        text(paragraph)
            .font_size(17.0)
            .line_height(25.0)
            .color(TEXT_COLOR)
            .selectable()
            .tint(ACCENT)
    });
    let page = scroll()
        .grow(1.0)
        .shrink(1.0)
        .scroll_indicator(MUTED_COLOR)
        .padding_edges(|| {
            let covered = Insets {
                top: 0.0,
                ..safe_area()
            };
            covered + Insets::all(20.0)
        })
        .gap(16.0)
        .child(subject)
        .child(sender(index))
        .children(paragraphs);
    column()
        .fill()
        .background(BACKGROUND)
        .child(toolbar(back.accessibility_label("Back"), actions))
        .child(page)
}

fn flag_button(index: usize) -> Element {
    let mailbox: Mailbox = *context().expect("the app provides the mailbox");
    let flagged = mailbox.flagged;
    let is_flagged = move || flagged.with(|flagged| flagged.contains(&index));
    let image = icon(move || if is_flagged() { FLAGGED } else { FLAG });
    button([image], is_flagged, move || toggle(flagged, index))
        .accessibility_label("Flag")
        .accessibility_checked(is_flagged)
}

fn sender(index: usize) -> Element {
    let name = text(content::sender(index))
        .font_size(16.0)
        .bold()
        .color(TITLE_COLOR);
    let recipient = text("to me").font_size(14.0).color(MUTED_COLOR);
    let time = text(content::time(index))
        .font_size(13.0)
        .color(MUTED_COLOR);
    row()
        .gap(12.0)
        .center()
        .child(avatar(move || index))
        .child(column().grow(1.0).child(name).child(recipient))
        .child(time)
}
