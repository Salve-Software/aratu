use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_shell::{Key, Modifiers};

use super::SHIFT;
use crate::host::fields::selection::tell_selections;
use crate::host::wishes::wishes;
use crate::host::{testing, text_input};
use crate::{
    Element, Headless, Node, Selection, Signal, batch, column, effect, element_ref, rich, scope,
    show, signal, span, text, text_area, text_input,
};

fn over(anchor: usize, caret: usize) -> Selection {
    Selection {
        anchor,
        caret,
        composing: None,
    }
}

struct Form {
    app: Headless,
    value: Signal<String>,
    selection: Signal<Selection>,
    is_focused: Signal<bool>,
}

fn form_at(text: &str, at: Selection, is_focused: bool) -> Form {
    let value = signal(text.to_owned());
    let (selection, is_focused) = (signal(at), signal(is_focused));
    let field = move || {
        let field = text_input(value).selection(selection).focused(is_focused);
        column().fill().child(field.size(200.0, 40.0))
    };
    let app = Headless::new(400.0, 200.0, 1.0, field);
    Form {
        app,
        value,
        selection,
        is_focused,
    }
}

fn form(text: &str) -> Form {
    form_at(text, Selection::default(), true)
}

fn caret() -> usize {
    let input = text_input::text_input().expect("a focused field");
    input.state.cursor
}

fn place(byte: usize) -> [f32; 2] {
    let caret = testing::caret_at(byte);
    [caret.x, caret.y + caret.h / 2.0]
}

#[test]
fn a_signal_says_what_is_selected() {
    let mut form = form("");
    form.app.type_text("caf\u{e9} \u{1f980}");
    assert_eq!(form.selection.get(), over(10, 10));
    form.app.press_key(Key::Left, SHIFT);
    assert_eq!(form.selection.get(), over(10, 6), "the whole crab");
    form.app.press_key(Key::Home, Modifiers::default());
    form.app.press_key(Key::End, SHIFT);
    assert_eq!(form.selection.get(), over(0, 10));
    form.app.press_key(Key::Backspace, Modifiers::default());
    assert_eq!(form.selection.get(), over(0, 0));
}

#[test]
fn a_finger_that_selects_is_told_too() {
    let mut form = form("one two");
    form.app.tap_at(10.0, 20.0);
    form.app.tap_at(10.0, 20.0);
    form.app.settle();
    assert_eq!(form.app.selected().as_deref(), Some("one"));
    assert_eq!(form.selection.get().range(), 0..3);
}

#[test]
fn the_menu_goes_away_where_the_app_selects() {
    let mut form = form("one two");
    form.app.press(place(1));
    form.app.advance(0.6);
    form.app.lift();
    assert!(wishes().menu.is_some());
    form.selection.set(over(0, 7));
    form.app.settle();
    assert_eq!(wishes().menu, None);
}

#[test]
fn an_app_can_hold_a_finger_back_as_it_selects() {
    let mut form = form("one two three");
    let selection = form.selection;
    effect(move || {
        let Selection { anchor, caret, .. } = selection.get();
        selection.set(over(anchor.max(4), caret.max(4)));
    });
    form.app.press(place(6));
    form.app.advance(0.6);
    assert_eq!(form.app.selected().as_deref(), Some("two"));
    form.app.move_finger(place(0), 0.2);
    assert_eq!(selection.get().range(), 4..7);
    form.app.move_finger(place(13), 0.2);
    assert_eq!(selection.get().range(), 4..13, "the finger still has it");
    form.app.lift();
}

#[test]
fn a_text_and_what_is_selected_in_it_are_told_at_once() {
    let mut form = form("");
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (value, selection, sees) = (form.value, form.selection, Rc::clone(&seen));
    effect(move || {
        let seen = (value.get(), selection.get().caret);
        sees.borrow_mut().push(seen);
    });
    form.app.type_text("a");
    form.app.compose("\u{e9}");
    let seen = seen.borrow();
    let seen: Vec<_> = seen.iter().map(|(text, at)| (text.as_str(), *at)).collect();
    assert_eq!(seen, [("", 0), ("a", 1), ("a\u{e9}", 3)]);
}

#[test]
fn an_app_selects_through_the_signal() {
    let mut form = form("one two");
    form.selection.set(over(4, 7));
    form.app.settle();
    assert_eq!(form.app.selected().as_deref(), Some("two"));
    form.app.type_text("crabs");
    assert_eq!(form.value.get(), "one crabs");
    form.selection.set(over(3, 0));
    form.app.settle();
    form.app.type_text("nice");
    assert_eq!(form.value.get(), "nice crabs");
}

#[test]
fn a_place_that_the_text_does_not_have_becomes_the_nearest() {
    let mut form = form("a\u{1f980}e\u{301}b");
    let places = [
        (over(2, 99), over(1, 9)),
        (over(4, 7), over(5, 8)),
        (over(usize::MAX, 3), over(9, 1)),
    ];
    for (asked, given) in places {
        form.selection.set(asked);
        form.app.settle();
        assert_eq!(form.selection.get(), given);
    }
}

#[test]
fn a_text_and_a_selection_written_together_both_count() {
    for text_comes_first in [true, false] {
        let mut form = form("");
        batch(|| {
            if text_comes_first {
                form.value.set("+55 11".to_owned());
            }
            form.selection.set(over(4, 6));
            if !text_comes_first {
                form.value.set("+55 11".to_owned());
            }
        });
        form.app.settle();
        assert_eq!(form.selection.get(), over(4, 6));
        assert_eq!(form.app.selected().as_deref(), Some("11"));
    }
}

#[test]
fn a_text_that_is_replaced_keeps_the_caret_where_it_was() {
    let mut form = form("");
    let value = form.value;
    effect(move || value.set(value.get().to_uppercase()));
    form.app.type_text("crb");
    form.selection.set(over(2, 2));
    form.app.type_text("a");
    assert_eq!((form.value.get().as_str(), caret()), ("CRAB", 3));
    value.set("C".to_owned());
    form.app.settle();
    assert_eq!((caret(), form.selection.get()), (1, over(1, 1)));
}

#[test]
fn a_field_with_no_signal_has_its_caret_after_a_text_that_is_replaced() {
    let value = signal("one".to_owned());
    let field = move || column().child(text_input(value).focused(signal(true)));
    let mut app = Headless::new(400.0, 200.0, 1.0, field);
    app.press_key(Key::Home, Modifiers::default());
    value.set("three".to_owned());
    app.settle();
    assert_eq!(caret(), 5);
}

#[test]
fn a_composition_is_told_and_ends_where_the_app_selects() {
    let mut form = form("one ");
    form.app.compose("caf");
    form.app.compose("caf\u{e9}");
    let composing = Selection {
        composing: Some(4..9),
        ..over(9, 9)
    };
    assert_eq!(form.selection.get(), composing);
    form.selection.set(over(4, 4));
    form.app.settle();
    assert_eq!(form.selection.get(), over(4, 4));
    assert_eq!(form.value.get(), "one caf\u{e9}");
    let state = text_input::text_input().expect("a focused field").state;
    assert_eq!((state.cursor, state.composing), (4, None));
}

#[test]
fn a_composition_beside_the_text_goes_into_it_where_the_app_selects() {
    let mut form = form("onetwo");
    form.selection.set(over(3, 3));
    form.app.settle();
    text_input::compose("\u{e9}");
    form.app.settle();
    let composing = Selection {
        composing: Some(3..3),
        ..over(3, 3)
    };
    assert_eq!(
        (form.selection.get(), form.value.get()),
        (composing, "onetwo".into())
    );
    form.selection.set(over(0, usize::MAX));
    form.app.settle();
    assert_eq!(form.value.get(), "one\u{e9}two");
    assert_eq!(
        form.selection.get(),
        over(0, 8),
        "to the end, as it was asked"
    );
}

#[test]
fn an_app_that_writes_back_what_it_read_leaves_the_keyboard_alone() {
    let mut form = form("");
    let (value, selection) = (form.value, form.selection);
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        counted.set(counted.get() + 1);
        value.set(value.get());
        let Selection { anchor, caret, .. } = selection.get();
        selection.set(over(anchor, caret));
    });
    form.app.compose("cr");
    form.app.compose("cra");
    let before = (runs.get(), wishes().fields_revision);
    form.app.settle();
    form.app.settle();
    assert_eq!((runs.get(), wishes().fields_revision), before);
    assert!(runs.get() <= 1 + 2 * 2, "{} runs", runs.get());
    let state = text_input::text_input().expect("a focused field").state;
    assert_eq!((state.text.as_str(), state.composing), ("cra", Some(0..3)));
}

#[test]
fn an_app_that_insists_on_a_place_that_is_not_there_is_left_alone() {
    let mut form = form("one");
    let selection = form.selection;
    let runs = Rc::new(Cell::new(0));
    let counted = Rc::clone(&runs);
    effect(move || {
        selection.get();
        counted.set(counted.get() + 1);
        selection.set(over(9, 9));
    });
    form.app.settle();
    assert!(runs.get() < 20, "{} runs", runs.get());
    let revision = wishes().fields_revision;
    runs.set(0);
    form.app.settle();
    assert_eq!(runs.get(), 0, "it changed nothing since");
    assert_eq!(wishes().fields_revision, revision, "nothing to draw");
    assert_eq!(caret(), 3);
}

#[test]
fn the_focus_starts_at_the_end_unless_something_is_selected() {
    let form = form("one two");
    assert_eq!((caret(), form.selection.get()), (7, over(7, 7)));

    let mut form = form_at("one two", over(0, 3), true);
    assert_eq!(form.app.selected().as_deref(), Some("one"));
    form.is_focused.set(false);
    form.app.settle();
    batch(|| {
        form.is_focused.set(true);
        form.selection.set(over(4, 7));
    });
    form.app.settle();
    assert_eq!(form.app.selected().as_deref(), Some("two"));
}

#[test]
fn an_app_that_notifies_again_has_the_caret_where_the_signal_says() {
    let mut form = form_at("one two", Selection::default(), false);
    batch(|| {
        form.is_focused.set(true);
        form.selection.update(|selection| *selection = over(0, 0));
    });
    form.app.settle();
    assert_eq!((caret(), form.selection.get()), (0, over(0, 0)));
}

fn described(value: Signal<String>, selection: Signal<Selection>) -> Element {
    let field = text_input(value).selection(selection);
    field.focused(signal(true)).size(200.0, 40.0)
}

#[test]
fn a_field_that_is_described_again_follows_the_signal_it_has_now() {
    let all = element_ref();
    let mut app = Headless::new(400.0, 200.0, 1.0, move || column().fill().reference(all));
    let value = signal("one two".to_owned());
    let (first, second) = (signal(Selection::default()), signal(over(4, 7)));
    let field = Node::new(described(value, first));
    all.node().expect("it is mounted").append(field);
    app.settle();
    app.press_key(Key::Left, SHIFT);
    field.describe(described(value, first).font_size(20.0));
    app.settle();
    assert_eq!(first.get(), over(7, 6), "it goes on");
    text_input::key(Key::Left, SHIFT);
    field.describe(described(value, first));
    app.settle();
    assert_eq!(first.get(), over(7, 5), "with what it had not told");

    field.describe(described(value, second));
    app.settle();
    assert_eq!(app.selected().as_deref(), Some("two"));
    app.press_key(Key::Left, Modifiers::default());
    assert_eq!((first.get(), second.get()), (over(7, 5), over(4, 4)));

    field.remove();
    app.settle();
    second.set(over(0, 1));
    app.settle();
    assert_eq!(second.get(), over(0, 1), "nobody is there to answer");
}

#[test]
fn an_arrow_key_goes_where_it_points_in_either_direction() {
    for (text, first, left, right) in [("abc", 1, 0, 2), ("שלום", 2, 4, 0)] {
        let mut form = form_at(text, over(first, first), true);
        let at = |form: &Form| form.selection.get().caret;
        let press = |form: &mut Form, key| form.app.press_key(key, Modifiers::default());
        press(&mut form, Key::Left);
        assert_eq!(at(&form), left, "{text}");
        press(&mut form, Key::Right);
        press(&mut form, Key::Right);
        assert_eq!(at(&form), right, "{text}");
        press(&mut form, Key::End);
        assert_eq!(at(&form), text.len(), "{text}");
        press(&mut form, Key::Home);
        assert_eq!(at(&form), 0, "{text}");
    }
}

#[test]
fn a_signal_that_goes_with_its_field_is_left_alone() {
    let is_shown = signal(true);
    let mut app = Headless::new(400.0, 200.0, 1.0, move || {
        let field = || {
            let value = signal("one".to_owned());
            described(value, signal(over(0, 3)))
        };
        column().child(show(is_shown, field))
    });
    assert_eq!(app.selected().as_deref(), Some("one"));
    app.press_key(Key::Left, Modifiers::default());
    is_shown.set(false);
    app.settle();
    assert_eq!(app.selected(), None);
}

#[test]
fn a_field_whose_signal_ended_before_it_goes_on() {
    let value = signal("one".to_owned());
    let (screen, selection) = scope(|| signal(Selection::default()));
    let field = move || column().child(described(value, selection));
    let mut app = Headless::new(400.0, 200.0, 1.0, field);
    screen.dispose();
    app.type_text(" two");
    app.press_key(Key::Left, SHIFT);
    assert_eq!(app.selected().as_deref(), Some("o"));
    assert_eq!(value.get(), "one two");
}

#[test]
fn a_text_that_is_only_read_says_what_is_selected() {
    let (plain, spans) = (signal(over(0, 0)), signal(over(4, 9)));
    let mut app = Headless::new(400.0, 200.0, 1.0, move || {
        let line = |line: Element, selection| line.selectable().selection(selection);
        let words = rich(|| vec![span("two "), span("three").bold()]);
        let first = line(text("one two"), plain).height(40.0);
        column()
            .fill()
            .child(first)
            .child(line(words, spans).height(40.0))
    });
    app.tap_at(10.0, 10.0);
    app.tap_at(10.0, 10.0);
    app.settle();
    assert_eq!(plain.get().range(), 0..3);
    assert_eq!(spans.get(), over(4, 9), "each has its own");
}

#[test]
fn a_field_with_many_lines_selects_over_them() {
    let (value, selection) = (signal("one\ntwo".to_owned()), signal(over(2, 5)));
    let area = move || text_area(value).selection(selection).focused(signal(true));
    let mut app = Headless::new(400.0, 200.0, 1.0, move || column().child(area()));
    assert_eq!(app.selected().as_deref(), Some("e\nt"));
    app.type_text("");
    assert_eq!(
        (value.get().as_str(), selection.get()),
        ("onwo", over(2, 2))
    );
}

#[test]
fn a_selection_is_told_once() {
    let form = form("one");
    assert!(!tell_selections());
    form.selection.set(over(0, 9));
    assert!(tell_selections());
    assert!(!tell_selections());
}
