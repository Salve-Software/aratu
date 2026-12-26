//! One note, which is written to the database while it is edited.

use std::rc::Rc;

use aratu::components::{page, theme};
use aratu::{Element, effect, go_back, on_cleanup, signal, text_area, text_input};

use crate::overview::DELETE;
use crate::store::{Note, Notes};

pub(crate) fn screen(id: i64) -> Element {
    let store = Notes::of_app();
    let saved = store
        .find(id)
        .with_untracked(|found| found.first().cloned());
    let saved = saved.unwrap_or_default();
    let (title, body) = (signal(saved.title), signal(saved.body));
    let is_deleted = signal(false);

    let mut is_mounting = true;
    let editor = Rc::clone(&store);
    effect(move || {
        let (title, body) = (title.get(), body.get());
        if !std::mem::take(&mut is_mounting) {
            editor.edit(Note { id, title, body });
        }
    });
    let closer = Rc::clone(&store);
    on_cleanup(move || {
        let is_empty = title.with(String::is_empty) && body.with(String::is_empty);
        if is_empty && !is_deleted.get() {
            closer.delete(id);
        }
    });

    let delete = move || {
        is_deleted.set(true);
        store.delete(id);
        go_back();
    };
    page("Note")
        .action(DELETE, "Delete note", delete)
        .gap(12.0)
        .child(
            text_input(title)
                .placeholder("Title")
                .font_size(26.0)
                .bold()
                .color(theme::text),
        )
        .child(
            text_area(body)
                .placeholder("Write something")
                .min_lines(12)
                .font_size(17.0)
                .line_height(26.0)
                .color(theme::text),
        )
        .into()
}
