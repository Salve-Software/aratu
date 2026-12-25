//! A bar of emoji in place of the keyboard. They go where the caret is.

use aratu::{Element, Insets, Selection, Signal, batch, hide_keyboard, row, show_keyboard, text};

const EMOJI: [&str; 8] = ["👍", "😂", "😍", "😮", "😢", "🙏", "🎉", "🔥"];

pub(crate) fn toggle(is_open: Signal<bool>) {
    let opens = !is_open.get();
    is_open.set(opens);
    if opens {
        hide_keyboard();
    } else {
        show_keyboard();
    }
}

fn insert(emoji: &str, draft: Signal<String>, selection: Signal<Selection>) {
    let selected = selection.with(Selection::range);
    let caret = selected.start + emoji.len();
    batch(|| {
        draft.update(|draft| draft.replace_range(selected, emoji));
        selection.set(Selection {
            anchor: caret,
            caret,
            composing: None,
        });
    });
}

pub(crate) fn bar(draft: Signal<String>, selection: Signal<Selection>) -> Element {
    let button = |emoji| {
        row()
            .flex(1.0)
            .height(44.0)
            .center()
            .on_tap(move || insert(emoji, draft, selection))
            .child(text(emoji).font_size(26.0))
    };
    row()
        .shrink(0.0)
        .padding_edges(Insets::horizontal(8.0))
        .children(EMOJI.map(button))
}
