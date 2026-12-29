//! The list of the notes, with a search.

use std::rc::Rc;

use aratu::components::{
    caption, icons, list_row, page, separator, swipe_action, swipeable, text_field,
};
use aratu::database::Live;
use aratu::writing::RichText;
use aratu::{Element, Signal, Spring, Stack, answer, column, context, list_of, saved, show, spawn};

use crate::store::{Note, Notes};
use crate::{Screen, Wish};

const SPRING: Spring = Spring::new(3.0, 1.0);

pub(crate) fn screen(screens: Stack<Screen>) -> Element {
    let store = Notes::of_app();
    let wish = context::<Wish>().expect("what the root provides");
    let search = saved("search", wish.search.clone());
    let notes = store.matching(search);
    let picks = wish.picks;
    let open = move |note: Note| {
        if picks {
            answer(title_of(&note));
        } else {
            screens.push(Screen::Editor(note.id));
        }
    };
    let rows = rows(notes, Rc::clone(&store), open);
    let add = move || {
        let store = Rc::clone(&store);
        spawn(async move {
            if let Ok(id) = store.add().await {
                screens.push(Screen::Editor(id));
            }
        });
    };
    let field = text_field(search).placeholder("Search");
    let content = column()
        .child(
            column()
                .padding_horizontal(16.0)
                .padding_vertical(8.0)
                .child(field),
        )
        .child(show(move || notes.is_empty(), move || nothing(search)))
        .child(rows.flex(1.0));
    page("Notes")
        .action(icons::ADD, "New note", add)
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

fn rows(notes: Live<Note>, store: Rc<Notes>, open: impl Fn(Note) + Copy + 'static) -> Element {
    let row = move |note: Signal<Note>| {
        let id = note.get_untracked().id;
        let content = list_row(move || title_of(&note.get()))
            .subtitle(move || first_line(&note.get().body))
            .chevron()
            .on_tap(move || open(note.get_untracked()));
        let content = column()
            .child(Element::from(content).flex(1.0))
            .child(separator());
        let store = Rc::clone(&store);
        let delete = swipe_action("Delete", move || store.delete(id));
        let row = swipeable(content).trailing(delete.icon(icons::DELETE).destructive());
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
    let first = body.lines().next().unwrap_or("Empty");
    RichText::from_markdown(first).plain()
}
