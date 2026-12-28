//! Comments with names and styles in them: after an `@` whoever it could be is over the keyboard.

use aratu::prelude::*;
use aratu::writing::{Editor, RichText, format_bar, rich_area, rich_text};

const PEOPLE: [(&str, &str); 4] = [
    ("1", "Ana"),
    ("2", "Andrew"),
    ("3", "Bruno"),
    ("4", "Clara"),
];

const FIRST: &str = "[@Bruno](mention:3), the tide is **low** at six. To bring:
- [x] Nets
- [ ] Two lamps";

#[derive(Clone, PartialEq)]
struct Comment {
    id: usize,
    text: RichText,
}

pub(crate) fn sample() -> Element {
    let first = Comment {
        id: 0,
        text: RichText::from_markdown(FIRST),
    };
    let comments = signal(vec![first]);
    let editor = Editor::of(saved("comment", RichText::new()));
    let send = move || {
        let id = comments.with(Vec::len);
        let text = editor.text();
        comments.push(Comment { id, text });
        editor.set_text("");
    };
    let is_empty = move || editor.text().is_empty();
    let area = rich_area(editor)
        .placeholder("Write a comment")
        .font_size(17.0)
        .color(theme::text)
        .max_lines(5);
    let send = icon_button(icons::SEND, "Send", send).disabled(is_empty);
    let writing = column()
        .gap(8.0)
        .child(names_for(editor))
        .child(
            row()
                .align(Align::Center)
                .child(card().flex(1.0).child(area))
                .child(send),
        )
        .child(format_bar(editor));
    page("At the pier")
        .each(comments, |it| it.id, move |it| comment_card(comments, it))
        .footer(writing)
        .into()
}

fn comment_card(comments: Signal<Vec<Comment>>, comment: Signal<Comment>) -> Element {
    let seen = signal(None);
    let check = move |changed| {
        let id = comment.get_untracked().id;
        comments.update(|all| all[id].text = changed);
    };
    let text = rich_text(move || comment.get().text)
        .on_check(check)
        .on_mention(move |id| seen.set(Some(name_of(id))));
    let who = move || seen.get().map(|name| format!("{name} was here at five"));
    let text = Element::from(text).font_size(17.0).color(theme::text);
    card().gap(8.0).child(text).child(caption(who))
}

fn names_for(editor: Editor) -> Element {
    let fitting = memo(move || {
        let typed = editor.typed_after('@').map(|typed| typed.to_lowercase());
        let fits = |name: &str| {
            let name = name.to_lowercase();
            typed.as_ref().is_some_and(|typed| name.starts_with(typed))
        };
        let people = PEOPLE.into_iter().filter(|(_, name)| fits(name));
        people.collect::<Vec<_>>()
    });
    let name_button = move |person: Signal<(&'static str, &'static str)>| {
        let (id, name) = person.get_untracked();
        let mention = move || editor.mention('@', &format!("@{name}"), id);
        button(name)
            .kind(ButtonKind::Secondary)
            .on_tap(mention)
            .into()
    };
    row()
        .gap(8.0)
        .wrap()
        .each(fitting, |(id, _)| *id, name_button)
}

fn name_of(id: &str) -> &'static str {
    let person = PEOPLE.into_iter().find(|(own, _)| *own == id);
    person.map_or("Nobody", |(_, name)| name)
}
