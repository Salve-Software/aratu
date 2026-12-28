//! The buttons that change what is written, for over the keyboard.

use aratu_components::{icon_button, icons, theme};
use aratu_ui::{Align, Element, Icon, horizontal_scroll, row, untrack};

use crate::icons::{
    BOLD, BULLETS, CHECKS, CODE, HEADING, INDENT, ITALIC, NUMBERS, OUTDENT, QUOTE, STRIKE,
    UNDERLINE,
};
use crate::words::Word;
use crate::{Editor, LineKind, Mark};

const HEIGHT: f32 = 48.0;
const GROUND_WHERE_IT_IS_ON: f32 = 0.14;

fn button(
    icon: Icon,
    word: Word,
    is_on: impl Fn() -> bool + Clone + 'static,
    on_tap: impl Fn() + 'static,
) -> Element {
    let ground = is_on.clone();
    let color = move || {
        let part = if ground() { GROUND_WHERE_IT_IS_ON } else { 0.0 };
        theme::accent().with_opacity(part)
    };
    row()
        .shrink(0.0)
        .radius(10.0)
        .background(color)
        .child(icon_button(icon, move || word.text(), on_tap).accessibility_selected(is_on))
}

fn of_letters(editor: Editor, icon: Icon, word: Word, mark: &'static Mark) -> Element {
    let is_on = move || editor.has(mark);
    button(icon, word, is_on, move || editor.toggle(mark))
}

fn of_lines(editor: Editor, icon: Icon, word: Word, kind: LineKind) -> Element {
    let is_on = move || editor.line().is_like(kind);
    button(icon, word, is_on, move || editor.toggle_line(kind))
}

fn step(
    icon: Icon,
    word: Word,
    may: impl Fn() -> bool + 'static,
    on_tap: impl Fn() + 'static,
) -> Element {
    button(icon, word, || false, on_tap).disabled(move || !may())
}

// Each tap makes it a smaller one, and the last a plain line.
fn heading(editor: Editor) -> Element {
    let is_on = move || matches!(editor.line(), LineKind::Heading(_));
    button(HEADING, Word::Heading, is_on, move || {
        editor.set_line(match untrack(|| editor.line()) {
            LineKind::Heading(level @ 1..=2) => LineKind::Heading(level + 1),
            LineKind::Heading(_) => LineKind::Plain,
            _ => LineKind::Heading(1),
        });
    })
}

/// A bar of buttons for what is written in a `rich_area`: headings, bold and other letters, lists, and
/// steps back. As the `footer` of a `page` it stands over the keyboard. Its children come after them.
#[track_caller]
pub fn format_bar(editor: Editor) -> Element {
    let is_item = move || editor.line().is_item();
    let buttons = [
        step(
            icons::UNDO,
            Word::Undo,
            move || editor.can_undo(),
            move || editor.undo(),
        ),
        step(
            icons::REDO,
            Word::Redo,
            move || editor.can_redo(),
            move || editor.redo(),
        ),
        heading(editor),
        of_letters(editor, BOLD, Word::Bold, &Mark::Bold),
        of_letters(editor, ITALIC, Word::Italic, &Mark::Italic),
        of_letters(editor, UNDERLINE, Word::Underline, &Mark::Underline),
        of_letters(editor, STRIKE, Word::Strike, &Mark::Strike),
        of_lines(editor, CHECKS, Word::Checks, LineKind::Check(false)),
        of_lines(editor, BULLETS, Word::Bullets, LineKind::Bullet),
        of_lines(editor, NUMBERS, Word::Numbers, LineKind::Number),
        step(OUTDENT, Word::Outdent, is_item, move || editor.outdent()),
        step(INDENT, Word::Indent, is_item, move || editor.indent()),
        of_lines(editor, QUOTE, Word::Quote, LineKind::Quote),
        of_letters(editor, CODE, Word::Code, &Mark::Code),
    ];
    horizontal_scroll()
        .height(HEIGHT)
        .shrink(0.0)
        .align(Align::Center)
        .padding_horizontal(4.0)
        .gap(2.0)
        .radius(14.0)
        .background(theme::field)
        .children(buttons)
}
