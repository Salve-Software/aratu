//! The list of the notes, with a search.

use std::rc::Rc;

use aratu::components::{
    caption, list_row, nav_bar, separator, swipe_action, swipeable, text_field,
};
use aratu::{
    Element, Icon, Insets, Signal, Spring, Stack, Transition, column, list, memo, safe_area, saved,
    show, spawn,
};

use crate::Screen;
use crate::store::{Note, Notes};

const ADD: Icon = Icon::new(include_str!("../icons/add.svg"));
pub(crate) const DELETE: Icon = Icon::new(include_str!("../icons/delete.svg"));
const ROW_HEIGHT: f32 = 68.0;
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
    column()
        .fill()
        .child(nav_bar("Notes").action(ADD, "New note", add))
        .child(
            column()
                .padding_edges(Insets::horizontal(16.0) + Insets::vertical(8.0))
                .child(field),
        )
        .child(show(
            move || notes.with(Vec::is_empty),
            move || nothing(search),
        ))
        .child(rows)
}

fn nothing(search: Signal<String>) -> Element {
    let is_searching = memo(move || !search.with(String::is_empty));
    column().padding(32.0).center().child(caption(move || {
        let reason = if is_searching.get() {
            "No note has this text"
        } else {
            "No notes yet"
        };
        reason.to_owned()
    }))
}

fn rows(notes: Signal<Vec<Note>>, store: Rc<Notes>, screens: Stack<Screen>) -> Element {
    let row = move |index: Signal<usize>| {
        let note = memo(move || notes.with(|notes| notes.get(index.get()).cloned()));
        let note = move || note.get().unwrap_or_default();
        let content = list_row(move || title_of(&note()))
            .subtitle(move || first_line(&note().body))
            .chevron()
            .on_tap(move || screens.push(Screen::Editor(note().id)));
        let content = column()
            .child(Element::from(content).flex(1.0))
            .child(separator());
        let store = Rc::clone(&store);
        let delete = swipe_action("Delete", move || store.delete(note().id));
        let row = swipeable(content)
            .trailing(delete.icon(DELETE).destructive())
            .item(move || note().id);
        let fold = Transition::still().height_fraction(0.0).spring(SPRING);
        Element::from(row).animate_layout(SPRING).transition(fold)
    };
    list(move || notes.with(Vec::len), ROW_HEIGHT, row)
        .keys(move |index| notes.with(|notes| notes.get(index).map(|note| note.id)))
        .flex(1.0)
        .padding_edges(|| Insets {
            top: 0.0,
            ..safe_area()
        })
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
