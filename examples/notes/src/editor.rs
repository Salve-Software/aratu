//! One note, which is written to the disk while it is edited.

use aratu::components::{icons, page, theme};
use aratu::writing::{Editor, RichText, format_bar, rich_area};
use aratu::{Element, Signal, column, effect, go_back, on_cleanup, signal, text_input};

use crate::store::{self, Note};

pub(crate) fn screen(id: u64) -> Element {
    let note = store::find(id).unwrap_or_default();
    let is_deleted = signal(false);
    let body = Editor::new(RichText::from_markdown(&note.body));
    let delete = move || {
        is_deleted.set(true);
        store::delete(id);
        go_back();
    };
    page("Note")
        .action(icons::DELETE, "Delete note", delete)
        .child(fields_of(id, note.title, body, is_deleted))
        .footer(format_bar(body))
        .into()
}

fn fields_of(id: u64, title: String, body: Editor, is_deleted: Signal<bool>) -> Element {
    let title = signal(title);
    let mut is_mounting = true;
    effect(move || {
        let (title, body) = (title.get(), body.text().to_markdown());
        if !std::mem::take(&mut is_mounting) {
            store::edit(Note { id, title, body });
        }
    });
    on_cleanup(move || {
        let is_empty = title.with(String::is_empty) && body.text().is_empty();
        if is_empty && !is_deleted.get() {
            store::delete(id);
        }
    });

    column()
        .shrink(0.0)
        .gap(12.0)
        .child(
            text_input(title)
                .placeholder("Title")
                .font_size(26.0)
                .bold()
                .color(theme::text),
        )
        .child(
            rich_area(body)
                .placeholder("Write something")
                .min_lines(12)
                .font_size(17.0)
                .line_height(26.0)
                .color(theme::text),
        )
}
