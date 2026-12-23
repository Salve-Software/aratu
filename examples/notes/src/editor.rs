//! One note, which is written to the database while it is edited.

use std::rc::Rc;

use aratu::components::{nav_bar, theme};
use aratu::{
    Element, Icon, Insets, Stack, column, effect, on_cleanup, safe_area, scroll, signal, text_area,
    text_input,
};

use crate::Screen;
use crate::store::{Note, Notes};

const DELETE: Icon = Icon::new(include_str!("../icons/delete.svg"));

pub(crate) fn screen(screens: Stack<Screen>, id: i64) -> Element {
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
        screens.pop();
    };
    let bar = nav_bar("Note")
        .on_back(move || {
            screens.pop();
        })
        .action(DELETE, "Delete note", delete);
    let fields = column()
        .shrink(0.0)
        .gap(12.0)
        .padding_edges(|| {
            Insets::all(20.0)
                + Insets {
                    top: 0.0,
                    ..safe_area()
                }
        })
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
        );
    column()
        .fill()
        .background(theme::background)
        .child(bar)
        .child(scroll().flex(1.0).child(fields))
}
