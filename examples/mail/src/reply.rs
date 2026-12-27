//! The reply to a message, which is quoted below the text field.

use aratu::{Element, Insets, Role, column, safe_area, saved, scroll, signal, text, text_area};

use crate::widgets::{button, button_label, side_insets, toolbar};
use crate::{
    ACCENT, BACKGROUND, BAR_COLOR, LINE_COLOR, MUTED_COLOR, Screens, TITLE_COLOR, content,
};

pub(crate) fn screen(screens: Screens, index: usize) -> Element {
    let body = saved("reply", String::new());
    let is_empty = move || body.with(|body| body.trim().is_empty());
    let close = move || {
        screens.pop();
    };
    let cancel = button([button_label("Cancel")], || true, close);
    let send = button(
        [button_label("Send")],
        move || !is_empty(),
        move || {
            if !is_empty() {
                close();
            }
        },
    );
    let recipient = text(format!("To {}", content::sender(index)))
        .font_size(15.0)
        .color(MUTED_COLOR);
    let subject = text(format!("Re: {}", content::subject(index)))
        .font_size(20.0)
        .bold()
        .color(TITLE_COLOR)
        .accessibility_role(Role::Header);
    let field = text_area(body)
        .focused(signal(true))
        .placeholder("Your answer")
        .font_size(17.0)
        .line_height(24.0)
        .color(TITLE_COLOR)
        .tint(ACCENT)
        .min_lines(4)
        .padding(12.0)
        .radius(10.0)
        .border(1.0, LINE_COLOR)
        .background(BAR_COLOR)
        .on_submit(move |_| close());
    let page = scroll()
        .grow(1.0)
        .padding_edges(|| {
            side_insets(20.0) + Insets::vertical(20.0) + Insets::bottom(safe_area().bottom)
        })
        .gap(12.0)
        .child(recipient)
        .child(subject)
        .child(field)
        .child(quote(index));
    column()
        .fill()
        .background(BACKGROUND)
        .child(toolbar(cancel, send.accessibility_disabled(is_empty)))
        .child(page)
}

fn quote(index: usize) -> Element {
    let author = text(format!("{} wrote:", content::sender(index)))
        .font_size(15.0)
        .color(MUTED_COLOR);
    let paragraphs = content::body(index).map(|paragraph| {
        text(paragraph)
            .font_size(15.0)
            .line_height(22.0)
            .color(MUTED_COLOR)
            .selectable()
            .tint(ACCENT)
    });
    column()
        .gap(10.0)
        .padding_edges(Insets::top(8.0))
        .child(author)
        .children(paragraphs)
}
