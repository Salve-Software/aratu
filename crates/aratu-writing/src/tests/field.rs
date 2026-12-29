//! The field, written in as somebody does.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_ui::{
    Element, Headless, Image, Keeper, Key, Modifiers, column, scroll, set_test_clipboard, signal,
    test_clipboard, test_clipboard_html,
};

use super::Random;
use crate::{Editor, LineKind, Mark, RichText, rich_area, rich_text};

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: false,
};
const COMMAND: Modifiers = Modifiers {
    command: true,
    ..NONE
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};

fn page(area: Element) -> Element {
    let area = area.placeholder("Write something");
    let area = area.accessibility_label("Note");
    column().fill().child(scroll().padding(20.0).child(area))
}

fn open(text: RichText) -> (Headless, Editor) {
    open_in(600.0, text)
}

fn open_in(height: f32, text: RichText) -> (Headless, Editor) {
    let kept = Rc::new(Cell::new(None));
    let keep = Rc::clone(&kept);
    let mut app = Headless::new(360.0, height, 1.0, move || {
        let editor = Editor::new(text);
        keep.set(Some(editor));
        page(rich_area(editor))
    });
    app.settle();
    (app, kept.get().expect("an editor"))
}

fn open_markdown(markdown: &str) -> (Headless, Editor) {
    let (mut app, editor) = open(RichText::from_markdown(markdown));
    app.tap("Note");
    app.press_key(Key::Down, COMMAND);
    (app, editor)
}

fn markdown(editor: Editor) -> String {
    editor.text().to_markdown()
}

fn value(app: &Headless) -> String {
    app.find("Note").expect("the field").value
}

#[test]
fn a_note_is_written_with_a_list_a_heading_and_bold_words() {
    let (mut app, editor) = open(RichText::new());
    app.tap("Note");
    app.type_text("# ");
    app.type_text("Trip");
    app.press_key(Key::Enter, NONE);
    app.type_text("- ");
    app.type_text("Passport");
    app.press_key(Key::Enter, NONE);
    app.press_key(Key::Character('b'), COMMAND);
    assert!(editor.has(&Mark::Bold));
    app.type_text("Charger");
    app.press_key(Key::Character('b'), COMMAND);
    app.type_text(" too");
    app.press_key(Key::Enter, NONE);
    app.press_key(Key::Enter, NONE);
    app.type_text("Done");
    assert_eq!(
        markdown(editor),
        "# Trip\n- Passport\n- **Charger** too\n\nDone"
    );
    assert_eq!(value(&app), "Trip\nPassport\nCharger too\nDone");
    assert_eq!(editor.line(), LineKind::Plain);
}

#[test]
fn enter_goes_on_in_bold_until_it_is_switched_off() {
    let (mut app, editor) = open_markdown("**one**");
    app.press_key(Key::Enter, NONE);
    assert!(editor.has(&Mark::Bold));
    app.press_key(Key::Enter, NONE);
    app.type_text("two");
    app.press_key(Key::Enter, NONE);
    app.press_key(Key::Character('b'), COMMAND);
    assert!(!editor.has(&Mark::Bold));
    app.type_text("three");
    assert_eq!(markdown(editor), "**one**\n\n**two**  \nthree");
}

#[test]
fn the_caret_goes_from_row_to_row_over_the_room_between_lines() {
    let (mut app, editor) = open_markdown("# One\n## Two\n- three\n- four\n\nfive");
    let line_of = |editor: Editor| {
        let plain = editor.text().plain();
        plain[..editor.selection().start].matches('\n').count()
    };
    assert_eq!(line_of(editor), 4);
    for line in [3, 2, 1, 0, 0] {
        app.press_key(Key::Up, NONE);
        assert_eq!(line_of(editor), line);
    }
    for line in [1, 2, 3, 4, 4] {
        app.press_key(Key::Down, NONE);
        assert_eq!(line_of(editor), line);
    }
}

#[test]
fn a_box_is_checked_with_a_tap_and_the_caret_stays() {
    let (mut app, editor) = open_markdown("- [ ] one\n- [ ] two");
    let caret = editor.selection();
    let [x, y, ..] = app.find("Note").expect("the field").frame;
    app.tap_at(x + 10.0, y + 10.0);
    assert_eq!(markdown(editor), "- [x] one\n- [ ] two");
    assert_eq!(editor.selection(), caret);
    assert!(app.is_keyboard_shown());
    app.tap_at(x + 10.0, y + 10.0);
    assert_eq!(markdown(editor), "- [ ] one\n- [ ] two");
    app.tap_at(x + 60.0, y + 10.0);
    assert!(
        editor.selection().start <= 3,
        "beside it the caret goes there"
    );
}

#[test]
fn words_are_undone_one_by_one() {
    let (mut app, editor) = open_markdown("");
    for letter in "one two".chars() {
        app.type_text(&letter.to_string());
    }
    app.press_key(Key::Backspace, NONE);
    app.press_key(Key::Backspace, NONE);
    app.press_key(Key::Character('b'), COMMAND);
    app.type_text("x");
    assert_eq!(markdown(editor), "one t**x**");
    let undone = ["one t", "one two", "one", ""].map(|_| {
        app.press_key(Key::Character('z'), COMMAND);
        markdown(editor)
    });
    assert_eq!(undone, ["one t", "one two", "one&#32;", ""]);
    assert!(!editor.can_undo() && editor.can_redo());
    for _ in 0..3 {
        editor.redo();
    }
    app.press_key(Key::Character('y'), COMMAND);
    assert_eq!(markdown(editor), "one t**x**");
    assert_eq!((editor.selection(), value(&app).as_str()), (6..6, "one tx"));
    editor.undo();
    app.type_text("y");
    assert!(
        !editor.can_redo(),
        "what was undone is gone with something new"
    );
}

#[test]
fn signs_that_became_a_list_come_back_with_undo() {
    let (mut app, editor) = open_markdown("");
    app.type_text("-");
    app.type_text(" ");
    assert_eq!(markdown(editor), "- ");
    app.press_key(Key::Character('z'), COMMAND);
    assert_eq!(value(&app), "- ");
    assert_eq!((editor.line(), editor.selection()), (LineKind::Plain, 2..2));
}

fn type_letters(app: &mut Headless, text: &str) {
    for letter in text.chars() {
        app.type_text(&letter.to_string());
    }
}

#[test]
fn signs_around_words_become_a_style_that_ends_there() {
    let (mut app, editor) = open_markdown("");
    type_letters(&mut app, "- Buy **bread**, _not_ `a*b*c` 2*3*4");
    assert_eq!(markdown(editor), "- Buy **bread**, *not* `a*b*c` 2\\*3\\*4");
    assert_eq!(value(&app), "Buy bread, not a*b*c 2*3*4");
    app.press_key(Key::Enter, NONE);
    type_letters(&mut app, "**x**");
    assert!(!editor.has(&Mark::Bold));
    app.press_key(Key::Character('z'), COMMAND);
    assert_eq!(
        value(&app).lines().last(),
        Some("**x**"),
        "for who wants the signs"
    );
    type_letters(&mut app, "y");
    assert_eq!(value(&app).lines().last(), Some("**x**y"));
}

#[test]
fn a_name_is_chosen_for_what_was_typed_after_a_sign() {
    let (mut app, editor) = open_markdown("Ask");
    app.type_text(" @");
    assert_eq!(editor.typed_after('@').as_deref(), Some(""));
    app.type_text("an");
    assert_eq!(editor.typed_after('@').as_deref(), Some("an"));
    editor.mention('@', "@Ana", "person 7");
    app.settle();
    assert_eq!(value(&app), "Ask @Ana ");
    assert_eq!((editor.selection(), editor.typed_after('@')), (9..9, None));
    app.press_key(Key::Left, NONE);
    app.press_key(Key::Left, NONE);
    assert_eq!(editor.selection(), 4..4, "it is one letter to the caret");
    app.press_key(Key::Right, SHIFT);
    assert_eq!(app.selected().as_deref(), Some("@Ana"));
    app.press_key(Key::Right, NONE);
    app.press_key(Key::Backspace, NONE);
    assert_eq!(value(&app), "Ask  ");
    assert_eq!(markdown(editor), "Ask &#32;");
}

fn select(app: &mut Headless, letters: usize) {
    for _ in 0..letters {
        app.press_key(Key::Left, SHIFT);
    }
}

#[test]
fn what_is_copied_keeps_its_styles_here_and_elsewhere() {
    let (mut app, editor) = open_markdown("# Trip\n- [x] **Pass**port");
    select(&mut app, 6);
    app.press_key(Key::Character('c'), COMMAND);
    assert_eq!(test_clipboard().as_deref(), Some("ssport"));
    assert_eq!(test_clipboard_html().as_deref(), Some("<b>ss</b>port"));
    app.press_key(Key::Up, COMMAND);
    app.press_key(Key::Character('v'), COMMAND);
    assert_eq!(markdown(editor), "# **ss**portTrip\n- [x] **Pass**port");
    assert_eq!(editor.selection(), 6..6);
    app.press_key(Key::Character('z'), COMMAND);
    assert_eq!(markdown(editor), "# Trip\n- [x] **Pass**port");

    app.press_key(Key::Character('a'), COMMAND);
    app.press_key(Key::Character('x'), COMMAND);
    assert_eq!(
        (value(&app).as_str(), editor.line()),
        ("", LineKind::Heading(1))
    );
    app.press_key(Key::Backspace, NONE);
    app.press_key(Key::Character('v'), COMMAND);
    assert_eq!(markdown(editor), "# Trip\n- [x] **Pass**port");

    set_test_clipboard("one", Some("<p>o<i>n</i>e</p><ul><li>two</li></ul>"));
    app.press_key(Key::Character('v'), COMMAND);
    assert_eq!(markdown(editor), "# Trip\n- [x] **Pass**porto*n*e\n- two");
    app.press_key(
        Key::Character('v'),
        Modifiers {
            command: true,
            ..SHIFT
        },
    );
    assert_eq!(
        markdown(editor),
        "# Trip\n- [x] **Pass**porto*n*e\n- twoone",
        "with Shift only the letters"
    );
}

#[test]
fn an_address_that_is_pasted_over_words_is_their_link() {
    let (mut app, editor) = open_markdown("See the map");
    select(&mut app, 3);
    set_test_clipboard("https://a.b/c", None);
    app.press_key(Key::Character('v'), COMMAND);
    assert_eq!(markdown(editor), "See the [map](https://a.b/c)");
    assert_eq!((value(&app).as_str(), editor.link()), ("See the map", None));
    app.press_key(Key::Left, NONE);
    assert_eq!(editor.link().as_deref(), Some("https://a.b/c"));
    app.press_key(Key::End, NONE);
    app.type_text(" ");
    app.type_text("or http://d.e.");
    assert_eq!(
        markdown(editor),
        "See the [map](https://a.b/c) or http\\://d.e."
    );
    app.press_key(Key::Enter, NONE);
    let linked = "See the [map](https://a.b/c) or [http://d.e](http://d.e).\n";
    assert_eq!(markdown(editor), linked);
    app.press_key(Key::Character('z'), COMMAND);
    assert_eq!(
        markdown(editor),
        "See the [map](https://a.b/c) or http\\://d.e.\n"
    );
}

#[test]
fn an_input_method_writes_and_corrects_with_the_styles_around() {
    let (mut app, editor) = open_markdown("- one\n- **bold**");
    for part in ["e", "er", "er "] {
        app.compose(part);
    }
    assert_eq!(value(&app), "one\nbolder ");
    assert_eq!(markdown(editor), "- one\n- **bolder**&#32;");
    app.compose("");
    app.type_text("x");
    assert_eq!(markdown(editor), "- one\n- **boldx**");
}

#[test]
fn what_is_composed_looks_as_what_it_becomes() {
    let look_of = |markdown: &str, composed: &str| {
        let (mut app, editor) = open_markdown(markdown);
        Keeper::compose(&editor, 4, composed);
        app.press_key(Key::Escape, NONE);
        app.settle();
        app.picture()
    };
    let composed = look_of("**bold** words", "er");
    let written = look_of("**bolder** words", "");
    assert_eq!(pixels_that_differ(&composed, &written), 0);
}

#[test]
fn a_link_that_is_read_is_tapped() {
    let told = Rc::new(RefCell::new(Vec::new()));
    let (of_link, of_mention) = (Rc::clone(&told), Rc::clone(&told));
    let text = "# See [the map](https://a.b)\n- [@Ana](mention:7) knows";
    let mut app = Headless::new(360.0, 600.0, 1.0, move || {
        let text = rich_text(RichText::from_markdown(text))
            .on_link(move |address| of_link.borrow_mut().push(address.to_owned()))
            .on_mention(move |id| of_mention.borrow_mut().push(id.to_owned()));
        column().fill().padding(20.0).child(text)
    });
    app.tap("the map");
    app.tap("@Ana");
    assert_eq!(*told.borrow(), ["https://a.b", "7"]);
    assert_eq!(app.read()[0], "See the map\n@Ana knows");
}

// Where two letters overlap, the one that came later is over the other.
fn pixels_that_differ(one: &Image, other: &Image) -> usize {
    let (one, other) = (one.pixels(), other.pixels());
    assert_eq!(one.len(), other.len());
    let pixels = one.chunks(4).zip(other.chunks(4));
    pixels.filter(|(one, other)| one != other).count()
}

// What a field shows after many changes is what one shows that opens with the text that came of them.
#[test]
fn a_field_that_was_written_in_looks_as_one_that_opens_with_its_text() {
    const TALLER_THAN_THE_TEXT: f32 = 2500.0;
    let mut random = Random(0xc0de);
    for round in 0..120 {
        let (mut app, editor) = open_in(TALLER_THAN_THE_TEXT, random.text(6));
        app.tap("Note");
        for step in 0..30 {
            let before = (editor.text(), editor.selection());
            let done = write_something(&mut random, &mut app, editor);
            let text = editor.text();
            let what = format!("round {round}, step {step}: {done} in {before:?}");
            let plain = text.plain();
            assert_eq!(value(&app), plain, "{what}: {text:?}");
            let selected = app.selected().unwrap_or_default();
            assert_eq!(selected, plain[editor.selection()], "{what}");
            let range = editor.selection();
            let is_whole = |object: &std::ops::Range<usize>| {
                let cuts = |at: usize| object.start < at && at < object.end;
                !cuts(range.start) && !cuts(range.end)
            };
            assert!(
                text.objects().iter().all(is_whole),
                "{what}: {range:?} of {:?} {:?}",
                text.plain(),
                text.objects()
            );
        }
        app.press_key(Key::Escape, NONE);
        app.settle();
        let written = app.picture();
        let text = editor.text();
        drop(app);
        let (mut fresh, _) = open_in(TALLER_THAN_THE_TEXT, text.clone());
        let others = pixels_that_differ(&written, &fresh.picture());
        assert!(others < 24, "round {round}, {others} pixels: {text:?}");
    }
}

// Returns what was done, for who looks into a failure.
fn write_something(random: &mut Random, app: &mut Headless, editor: Editor) -> String {
    let keys = [
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Home,
        Key::End,
    ];
    let modifiers = random.one_of(&[NONE, NONE, SHIFT]);
    let done = match random.below(16) {
        0 | 1 => {
            let typed = random.letters(2);
            app.type_text(&typed);
            format!("typed {typed:?}")
        }
        2 => {
            app.type_text(" ");
            "typed a blank".into()
        }
        3..=5 => {
            let key = random.one_of(&[Key::Enter, Key::Backspace, Key::Delete]);
            app.press_key(key, NONE);
            format!("{key:?}")
        }
        6 | 7 => {
            for _ in 0..random.below(6) {
                app.press_key(random.one_of(&keys), modifiers);
            }
            "moved the caret".into()
        }
        8 => {
            let typed = random.one_of(&["a", "ab", "é", "漢字", "a b"]);
            app.compose(typed);
            format!("composed {typed:?}")
        }
        9 => {
            let mark = random.mark();
            editor.toggle(&mark);
            format!("{mark:?}")
        }
        10 => {
            let kind = random.kind();
            editor.toggle_line(kind);
            app.press_key(Key::Tab, modifiers);
            format!("{kind:?} and Tab")
        }
        11 => {
            let letter = random.one_of(&['c', 'x', 'v']);
            app.press_key(Key::Character(letter), COMMAND);
            format!("Command and {letter}, with {:?}", test_clipboard_html())
        }
        12 => {
            let html = random.text(3).to_html();
            set_test_clipboard("", Some(&html));
            app.press_key(Key::Character('v'), COMMAND);
            format!("pasted {html}")
        }
        13 | 14 => {
            let plain = editor.text().plain();
            let mut ends = [0; 2].map(|_| plain.floor_char_boundary(random.below(plain.len() + 1)));
            ends.sort_unstable();
            let by = random.letters(2);
            app.correct(ends[0]..ends[1], &by);
            format!("corrected {ends:?} to {by:?}")
        }
        _ if random.below(3) == 0 => {
            editor.redo();
            "redid".into()
        }
        _ => {
            editor.undo();
            "undid".into()
        }
    };
    app.settle();
    done
}

#[test]
fn a_screen_reader_finds_each_box_after_the_text() {
    let (mut app, editor) = open_markdown("# Trip\n- [x] Passport\n- [ ] \n- [ ] Charger");
    let boxes = |app: &Headless| {
        let elements = app.elements().into_iter();
        let checked = elements.filter_map(|it| Some((it.label.clone(), it.state.checked?)));
        checked.collect::<Vec<_>>()
    };
    let told = [("Passport", true), ("Charger", false)];
    assert_eq!(
        boxes(&app),
        told.map(|(label, is_on)| (label.to_owned(), is_on))
    );
    app.tap("Charger");
    assert_eq!(
        markdown(editor),
        "# Trip\n- [x] Passport\n- [ ] \n- [x] Charger"
    );
    assert_eq!(boxes(&app)[1], ("Charger".to_owned(), true));
    assert!(app.is_keyboard_shown());
    app.press_key(Key::Character('z'), COMMAND);
    assert_eq!(boxes(&app)[1], ("Charger".to_owned(), false));
}

#[test]
fn a_list_that_is_read_has_its_boxes_checked_where_the_app_wants_it() {
    let list = Rc::new(Cell::new(None));
    let keep = Rc::clone(&list);
    let mut app = Headless::new(360.0, 600.0, 1.0, move || {
        let text = signal(RichText::from_markdown(
            "- [ ] [Bread](https://a.b)\n- [x] Milk",
        ));
        keep.set(Some(text));
        let opened = |_: &str| {};
        let list = rich_text(text)
            .on_check(move |changed| text.set(changed))
            .on_link(opened);
        column()
            .fill()
            .padding(20.0)
            .child(list)
            .child(rich_text(text))
    });
    let list = list.get().expect("a signal");
    let [x, y, width, height] = app.find("Milk").expect("its box").frame;
    assert!(
        width > 24.0 && height > 24.0,
        "large enough for a finger: {width} {height}"
    );
    app.tap_at(x + width / 2.0, y + height / 2.0);
    assert_eq!(
        list.get().to_markdown(),
        "- [ ] [Bread](https://a.b)\n- [ ] Milk"
    );
    app.tap("Milk");
    assert_eq!(
        list.get().to_markdown(),
        "- [ ] [Bread](https://a.b)\n- [x] Milk"
    );
    let boxes: Vec<_> = app
        .elements()
        .into_iter()
        .filter(|it| it.state.checked.is_some())
        .collect();
    let is_off: Vec<bool> = boxes.iter().map(|it| it.state.disabled).collect();
    assert_eq!(
        is_off,
        [false, false, true, true],
        "the second one is only read"
    );
}
