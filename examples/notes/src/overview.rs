//! The list of the notes, with a search.

use std::rc::Rc;

use aratu::components::{caption, list_row, page, separator, swipe_action, swipeable, text_field};
use aratu::{Element, Icon, Signal, Spring, Stack, column, list_of, saved, show, spawn};

use crate::Screen;
use crate::store::{Note, Notes};

const ADD: Icon = Icon::new(include_str!("../icons/add.svg"));
pub(crate) const DELETE: Icon = Icon::new(include_str!("../icons/delete.svg"));
const SPRING: Spring = Spring::new(3.0, 1.0);

pub(crate) fn screen(screens: Stack<Screen>) -> Element {
    let store = Notes::of_app();
    let search = saved("search", String::new());
    let notes = store.matching(search);
    let rows = rows(notes, Rc::clone(&store), screens);
    let add = move || {
        let store = Rc::clone(&store);
        spawn(async move {
            if let Ok(id) = store.add().await {
                screens.push(Screen::Editor(id));
            }
        });
    };
    let field = text_field(search).placeholder("Search");
    let is_empty = move || notes.with(Vec::is_empty);
    let content = column()
        .child(
            column()
                .padding_horizontal(16.0)
                .padding_vertical(8.0)
                .child(field),
        )
        .child(show(is_empty, move || nothing(search)))
        .child(rows.flex(1.0));
    page("Notes")
        .action(ADD, "New note", add)
        .filled_by(content)
        .into()
}

fn nothing(search: Signal<String>) -> Element {
    let reason = move || {
        if search.with(String::is_empty) {
            "No notes yet"
        } else {
            "No note has this text"
        }
    };
    column().padding(32.0).center().child(caption(reason))
}

fn rows(notes: Signal<Vec<Note>>, store: Rc<Notes>, screens: Stack<Screen>) -> Element {
    let row = move |note: Signal<Note>| {
        let id = note.get_untracked().id;
        let content = list_row(move || title_of(&note.get()))
            .subtitle(move || first_line(&note.get().body))
            .chevron()
            .on_tap(move || screens.push(Screen::Editor(id)));
        let content = column()
            .child(Element::from(content).flex(1.0))
            .child(separator());
        let store = Rc::clone(&store);
        let delete = swipe_action("Delete", move || store.delete(id));
        let row = swipeable(content).trailing(delete.icon(DELETE).destructive());
        Element::from(row).folding(SPRING)
    };
    list_of(notes, |note| note.id, row)
}

fn title_of(note: &Note) -> String {
    if note.title.is_empty() {
        "Untitled".into()
    } else {
        note.title.clone()
    }
}

fn first_line(body: &str) -> String {
    body.lines().next().unwrap_or("Empty").to_owned()
}
