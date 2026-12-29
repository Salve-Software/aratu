//! One note, which is written to the database while it is edited.

use std::rc::Rc;

use aratu::components::{icons, page, theme};
use aratu::writing::{Editor, RichText, format_bar, rich_area};
use aratu::{Element, Signal, column, effect, go_back, on_cleanup, show, signal, text_input};

use crate::store::{Note, Notes};

pub(crate) fn screen(id: i64) -> Element {
    let store = Notes::of_app();
    let found = store.find(id);
    let is_deleted = signal(false);
    let body = Editor::new(RichText::new());
    let delete = {
        let store = Rc::clone(&store);
        move || {
            is_deleted.set(true);
            store.delete(id);
            go_back();
        }
    };
    let is_open = move || is_deleted.get() || found.with(|found| !found.is_empty());
    let fields = move || {
        let note = found.with_untracked(|found| found.first().cloned());
        fields_of(note.unwrap_or_default(), body, &store, is_deleted)
    };
    page("Note")
        .action(icons::DELETE, "Delete note", delete)
        .child(show(is_open, fields))
        .footer(format_bar(body))
        .into()
}

fn fields_of(note: Note, body: Editor, store: &Rc<Notes>, is_deleted: Signal<bool>) -> Element {
    let id = note.id;
    let title = signal(note.title);
    body.set_text(RichText::from_markdown(&note.body));
    let mut is_mounting = true;
    let editor = Rc::clone(store);
    effect(move || {
        let (title, body) = (title.get(), body.text().to_markdown());
        if !std::mem::take(&mut is_mounting) {
            editor.edit(Note { id, title, body });
        }
    });
    let closer = Rc::clone(store);
    on_cleanup(move || {
        let is_empty = title.with(String::is_empty) && body.text().is_empty();
        if is_empty && !is_deleted.get() {
            closer.delete(id);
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
