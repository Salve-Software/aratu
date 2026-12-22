//! Selecting text with a finger: long presses, handles and the platform's menu.

use std::time::{Duration, Instant};

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{EditState, Key, Modifiers};

use crate::host::handles::Manner;
use crate::host::{baking, gestures, placing, testing, writing};
use crate::{
    Element, Signal, column, fling, mount, row, scroll, show, signal, text_area, text_input,
};

const TEXT: &str = "The crabs climb the roots when the tide comes in, and come down to eat \
                    when it leaves the mud to the sun and to them.";
const TINT: Rgba = Rgba::rgb(0, 90, 200);
const VIEW: (f32, f32) = (300.0, 400.0);

fn flush(scene: &mut Scene) {
    placing::flush(scene, VIEW.0, VIEW.1, 1.0);
}

fn open(root: Element, manner: Manner) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    testing::set_manner(manner);
    scene
}

fn area(value: Signal<String>) -> Element {
    let area = text_area(value).font_size(16.0).line_height(20.0);
    column().fill().padding(20.0).child(area.tint(TINT))
}

fn opened(manner: Manner) -> (Scene, Signal<String>) {
    let value = signal(TEXT.to_owned());
    (open(area(value), manner), value)
}

/// The middle of the row a caret at a byte is on.
fn point(byte: usize) -> [f32; 2] {
    let caret = testing::caret_at(byte);
    [caret.x, caret.y + caret.h / 2.0]
}

/// Where the drop hanging from an end of the selection is.
fn drop_of(byte: usize, side: f32) -> [f32; 2] {
    let caret = testing::caret_at(byte);
    [caret.x + side * 11.0, caret.y + caret.h + 11.0]
}

fn down(scene: &mut Scene, [x, y]: [f32; 2]) {
    gestures::pointer_down(scene, x, y, true, 0.0);
    flush(scene);
}

fn moved(scene: &mut Scene, [x, y]: [f32; 2]) {
    gestures::pointer_move(x, y, 0.8);
    flush(scene);
}

fn up(scene: &mut Scene, [x, y]: [f32; 2]) -> bool {
    let lifted = gestures::pointer_up(scene, x, y, 0.9);
    flush(scene);
    lifted.field
}

/// A finger that goes down and stays for as long as a long press takes.
fn stay(scene: &mut Scene, at: [f32; 2]) {
    down(scene, at);
    assert_eq!(gestures::hold_due(), Some(0.5));
    gestures::hold(0.5);
    flush(scene);
}

fn selected() -> (usize, usize) {
    let state = writing::text_input().expect("a field has the focus").state;
    (state.anchor, state.cursor)
}

fn word(of: &str) -> (usize, usize) {
    let start = TEXT.find(of).expect("a word of the text");
    (start, start + of.len())
}

/// The quads of the handles, which are in the layer above all others.
fn handles(scene: &Scene) -> Vec<Rect> {
    let top = &scene[*scene.order().last().expect("a layer")];
    let quads = top.quads.rects().iter().zip(top.quads.styles());
    let shown = quads.filter(|(rect, style)| rect.w > 0.0 && style.fill == TINT);
    let place = top.placement().transform;
    match top.hit_testable() {
        true => Vec::new(),
        false => shown.map(|(rect, _)| place.bounds(*rect)).collect(),
    }
}

#[test]
fn a_finger_that_stays_selects_the_word_under_it() {
    let (mut scene, _) = opened(Manner::Drops);
    let (start, end) = word("crabs");
    stay(&mut scene, point(start + 2));

    assert_eq!(selected(), (start, end));
    assert_eq!(writing::menu(), None, "not before it lifts");
    assert_eq!(handles(&scene).len(), 4, "a circle and a corner each");
    assert!(up(&mut scene, point(start + 2)), "the keyboard comes");

    let [left, right] = [start, end].map(testing::caret_at);
    let menu = writing::menu().expect("a menu over the word");
    let drops = 22.0;
    assert_eq!(menu, [left.x, left.y, right.x - left.x, 20.0 + drops]);
    assert_eq!(selected(), (start, end), "lifting is no tap");
    let input = writing::text_input().expect("a field has the focus");
    assert_eq!(input.menu, Some(menu));
}

#[test]
fn a_finger_that_stays_and_moves_adds_what_it_passes() {
    let (mut scene, _) = opened(Manner::Drops);
    let (start, end) = word("climb");
    stay(&mut scene, point(start + 1));

    let (_, roots) = word("roots");
    moved(&mut scene, point(roots));
    assert_eq!(selected(), (start, roots));
    moved(&mut scene, point(start + 3));
    assert_eq!(selected(), (start, end), "the word stays whole");
    moved(&mut scene, point(5));
    assert_eq!(selected(), (end, 5));
    up(&mut scene, point(5));
    assert!(writing::menu().is_some());
}

#[test]
fn a_handle_pulls_its_end_and_goes_past_the_other() {
    let (mut scene, _) = opened(Manner::Drops);
    let (start, end) = word("climb");
    stay(&mut scene, point(start + 1));
    up(&mut scene, point(start + 1));

    let grabbed = drop_of(end, 1.0);
    down(&mut scene, grabbed);
    assert_eq!(writing::menu(), None, "away while the finger has a handle");
    let by = [point(end)[0] - grabbed[0], point(end)[1] - grabbed[1]];
    let pull = |scene: &mut Scene, byte: usize| {
        let to = point(byte);
        moved(scene, [to[0] - by[0], to[1] - by[1]]);
        selected()
    };
    let (_, roots) = word("roots");
    assert_eq!(pull(&mut scene, roots), (start, roots));
    let tide = word("tide").0;
    assert_eq!(pull(&mut scene, tide), (start, tide), "a row further down");
    assert_eq!(pull(&mut scene, start), (start, tide), "never nothing");
    assert_eq!(pull(&mut scene, 4), (start, 4), "on the other side");
    assert!(!up(&mut scene, point(4)), "no keyboard for a handle");
    let menu = writing::menu().expect("back with the finger up");
    assert_eq!(menu[0], testing::caret_at(4).x);

    let first = drop_of(4, -1.0);
    down(&mut scene, first);
    moved(&mut scene, [first[0] - 300.0, first[1]]);
    assert_eq!(selected(), (start, 0), "the other handle, by its end");
}

#[test]
fn the_first_handle_pulls_the_first_end() {
    let (mut scene, _) = opened(Manner::Drops);
    let (start, end) = word("climb");
    stay(&mut scene, point(start + 1));
    up(&mut scene, point(start + 1));
    assert_eq!(selected(), (start, end), "the caret is at the last");

    let first = drop_of(start, -1.0);
    down(&mut scene, first);
    let to = point(4);
    let by = [point(start)[0] - first[0], point(start)[1] - first[1]];
    moved(&mut scene, [to[0] - by[0], to[1] - by[1]]);
    assert_eq!(selected(), (end, 4));
}

#[test]
fn an_end_where_a_row_breaks_without_a_blank_stays_on_that_row() {
    let mut scene = open(area(signal("漢字".repeat(40))), Manner::Drops);
    stay(&mut scene, point(3));
    up(&mut scene, point(3));
    let last = drop_of(selected().1, 1.0);
    down(&mut scene, last);
    moved(&mut scene, [285.0, last[1]]);

    let [row, next] = [0, selected().1].map(|byte| testing::caret_at(byte).y);
    assert!(next > row, "it is as well where the next row begins");
    let drops = handles(&scene);
    assert!(drops.iter().all(|drop| drop.y == drops[0].y), "{drops:?}");
}

#[test]
fn the_ends_of_a_word_are_on_its_row_wherever_it_is() {
    let (mut scene, _) = opened(Manner::Drops);
    let mut rows = std::collections::BTreeSet::new();
    let words = TEXT.split_whitespace().scan(0, |from, word| {
        let start = *from + TEXT[*from..].find(word).expect("a word of the text");
        *from = start + word.len();
        Some(start)
    });
    for start in words {
        writing::leave_field();
        stay(&mut scene, point(start));
        up(&mut scene, point(start));
        let drops = handles(&scene);
        assert!(drops.iter().all(|drop| drop.y == drops[0].y), "{drops:?}");
        rows.insert(drops[0].y as i32);
    }
    assert!(rows.len() > 3, "words at the ends of rows: {rows:?}");
}

#[test]
fn a_tap_leaves_a_caret_with_a_handle_that_brings_the_menu() {
    let (mut scene, _) = opened(Manner::Drops);
    let at = point(12);
    down(&mut scene, at);
    assert!(up(&mut scene, at));

    assert_eq!(selected(), (12, 12));
    assert_eq!(writing::menu(), None);
    let drop = handles(&scene);
    assert_eq!(drop.len(), 2, "one drop, turned to hang from the caret");
    let caret = testing::caret_at(12);
    let middle = drop[0].x + drop[0].w / 2.0;
    assert!((middle - caret.x).abs() < 1.0, "{drop:?} under {caret:?}");

    let handle = [caret.x, caret.y + caret.h + 15.0];
    down(&mut scene, handle);
    up(&mut scene, handle);
    let menu = writing::menu().expect("paste, at least");
    assert_eq!([menu[0], menu[1]], [caret.x, caret.y]);
    down(&mut scene, handle);
    up(&mut scene, handle);
    assert_eq!(writing::menu(), None, "and away with another");

    down(&mut scene, handle);
    moved(&mut scene, [handle[0] + 40.0, handle[1]]);
    up(&mut scene, [handle[0] + 40.0, handle[1]]);
    assert!(selected().0 > 12, "it takes the caret along");
    assert_eq!(writing::menu(), None);
}

#[test]
fn on_ios_a_finger_that_stays_takes_the_caret_along() {
    let (mut scene, _) = opened(Manner::Pins);
    stay(&mut scene, point(6));
    assert_eq!(selected(), (6, 6));
    moved(&mut scene, point(20));
    assert_eq!(selected(), (20, 20));
    assert_eq!(handles(&scene), [], "a caret has no handle there");
    let loupe = || writing::text_input().expect("a field has the focus").loupe;
    assert_eq!(loupe(), writing::caret().0, "a loupe over the caret");
    up(&mut scene, point(20));
    assert_eq!(loupe(), None);
    assert!(writing::menu().is_some());

    down(&mut scene, point(20));
    up(&mut scene, point(20));
    assert_eq!(writing::menu(), None, "a tap on the caret puts it away");
    let again = point(20);
    gestures::pointer_down(&mut scene, again[0], again[1], true, 5.0);
    gestures::pointer_up(&scene, again[0], again[1], 5.1);
    assert!(writing::menu().is_some(), "and brings it");
}

#[test]
fn two_taps_select_a_word_between_pins() {
    let (mut scene, _) = opened(Manner::Pins);
    let (start, end) = word("crabs");
    for _ in 0..2 {
        down(&mut scene, point(start + 2));
        up(&mut scene, point(start + 2));
    }
    assert_eq!(selected(), (start, end));
    assert!(writing::menu().is_some());
    let pins = handles(&scene);
    let [left, right] = [start, end].map(testing::caret_at);
    assert_eq!(pins.len(), 4, "a bar and a ball each");
    assert_eq!((pins[0].w, pins[0].h), (2.0, left.h));
    assert!(pins[1].y + pins[1].h <= left.y + 1.0, "a ball above");
    assert!(pins[3].y >= right.y + right.h - 1.0, "and one below");
}

#[test]
fn keys_edits_and_a_mouse_put_the_handles_away() {
    let acts: [fn(&mut Scene); 4] = [
        |_| writing::type_text("a"),
        |_| writing::key(Key::Right, Modifiers::default()),
        |_| writing::compose("á"),
        |scene| {
            gestures::pointer_down(scene, 60.0, 30.0, false, 3.0);
            gestures::pointer_up(scene, 60.0, 30.0, 3.1);
        },
    ];
    for (at, act) in acts.into_iter().enumerate() {
        let (mut scene, _) = opened(Manner::Drops);
        stay(&mut scene, point(6));
        up(&mut scene, point(6));
        assert_eq!(handles(&scene).len(), 4);
        act(&mut scene);
        flush(&mut scene);
        assert_eq!(
            (handles(&scene).len(), writing::menu()),
            (0, None),
            "act {at}"
        );
    }
}

#[test]
fn what_the_menu_selects_keeps_the_handles_and_the_menu() {
    let (mut scene, value) = opened(Manner::Drops);
    stay(&mut scene, point(6));
    up(&mut scene, point(6));
    writing::close_menu();
    assert_eq!(writing::menu(), None);

    let all = |text: &str| EditState {
        text: text.to_owned(),
        anchor: 0,
        cursor: text.len(),
        composing: None,
    };
    writing::restore(all(TEXT));
    flush(&mut scene);
    assert_eq!(selected(), (0, TEXT.len()));
    assert_eq!(handles(&scene).len(), 4);
    let menu = writing::menu().expect("cut and copy now");
    assert_eq!([menu[0], menu[2]], [20.0, 260.0], "as wide as the field");

    writing::restore(all("cut"));
    flush(&mut scene);
    assert_eq!(value.get(), "cut");
    assert_eq!((handles(&scene).len(), writing::menu()), (0, None));
}

#[test]
fn an_end_out_of_sight_has_no_handle_and_a_page_that_moves_no_menu() {
    let value = signal([TEXT; 6].join("\n"));
    let position = signal(0.0);
    let area = text_area(value).font_size(16.0).line_height(20.0);
    let page = scroll().fill().position(position).child(area.tint(TINT));
    let mut scene = open(page.padding(20.0), Manner::Drops);
    stay(&mut scene, point(6));
    moved(&mut scene, point(TEXT.len() + 10));
    up(&mut scene, point(TEXT.len() + 10));
    assert_eq!(handles(&scene).len(), 4);

    down(&mut scene, [150.0, 300.0]);
    moved(&mut scene, [150.0, 280.0]);
    moved(&mut scene, [150.0, 240.0]);
    assert_eq!(writing::menu(), None, "the finger scrolls");
    assert_eq!(
        handles(&scene).len(),
        2,
        "the first end is above the window"
    );
    up(&mut scene, [150.0, 240.0]);
    gestures::pointer_cancel();
    assert!(position.get() > 20.0);
    while testing::coast(0.1) {
        flush(&mut scene);
    }
    flush(&mut scene);
    let menu = writing::menu().expect("over what is seen of the selection");
    assert_eq!(menu[1], 0.0, "from the top of the window: {menu:?}");
}

#[test]
fn a_page_that_glides_by_itself_shows_no_handles_until_it_rests() {
    let value = signal([TEXT; 9].join("\n"));
    let position = signal(0.0);
    let area = text_area(value).font_size(16.0).line_height(20.0);
    let page = scroll().fill().position(position).child(area.tint(TINT));
    let mut scene = open(page.padding(20.0), Manner::Pins);
    let word = point(TEXT.len() + 10);
    for _ in 0..2 {
        down(&mut scene, word);
        up(&mut scene, word);
    }
    assert_eq!(handles(&scene).len(), 4);

    fling(position, 200.0);
    testing::coast(0.0);
    assert!((0..4).any(|_| baking::bake(&mut scene)), "told ahead");
    assert_eq!((handles(&scene).len(), writing::menu()), (0, None));
    testing::pass(Duration::from_secs(20));
    baking::catch_up(Instant::now());
    flush(&mut scene);
    assert!(position.get() > 10.0);
    assert_eq!(handles(&scene).len(), 4);
    assert!(writing::menu().is_some());
}

/// Lets time pass with the pointer at rest, long enough for some rows more to be selected.
fn rest(scene: &mut Scene, times: u32) {
    let now = Instant::now();
    for time in 1..=times {
        writing::pull_on(now + Duration::from_millis(100) * time);
        flush(scene);
    }
}

#[test]
fn a_selection_goes_on_while_the_finger_rests_at_an_edge() {
    let lines = (0..60).map(|line| format!("{line:02} crabs"));
    let value = signal(lines.collect::<Vec<_>>().join("\n"));
    let field = text_area(value).font_size(16.0).line_height(20.0);
    let area = column().fill().padding(20.0).child(field.max_lines(6));
    let mut scene = open(area, Manner::Drops);
    let row = |byte: usize| byte / "00 crabs\n".len();
    stay(&mut scene, point(9 + 4));
    assert_eq!(selected(), (12, 17));

    moved(&mut scene, [60.0, 70.0]);
    assert_eq!(
        (row(selected().1), writing::pull_due()),
        (2, None),
        "well inside"
    );
    moved(&mut scene, [60.0, 135.0]);
    assert_eq!(row(selected().1), 5, "the last row that shows");
    assert!(writing::pull_due().is_some());
    rest(&mut scene, 10);
    assert_eq!((selected().0, row(selected().1)), (12, 15));
    let caret = writing::caret().0.expect("a caret");
    assert!(
        caret[1] > 100.0 && caret[1] < 140.0,
        "it stays in sight: {caret:?}"
    );

    moved(&mut scene, [60.0, 24.0]);
    rest(&mut scene, 30);
    assert_eq!(row(selected().1), 0, "and back, past where it began");
    moved(&mut scene, [60.0, 80.0]);
    assert_eq!(writing::pull_due(), None);
    moved(&mut scene, [60.0, 135.0]);
    up(&mut scene, [60.0, 135.0]);
    assert_eq!(writing::pull_due(), None, "the finger is up");
}

#[test]
fn a_mouse_that_selects_past_the_end_of_a_field_scrolls_it() {
    let value = signal("many crabs in a line ".repeat(8));
    let field = text_input(value).font_size(16.0).width(200.0);
    let mut scene = open(column().fill().padding(20.0).child(field), Manner::Drops);
    gestures::pointer_down(&mut scene, 40.0, 30.0, false, 0.0);
    flush(&mut scene);
    moved(&mut scene, [260.0, 30.0]);
    let (start, before) = selected();
    rest(&mut scene, 20);
    let (anchor, after) = selected();
    assert_eq!(anchor, start);
    assert!(after >= before + 20, "{before} to {after}");
    let caret = writing::caret().0.expect("a caret");
    assert!((200.0..222.0).contains(&caret[0]), "at its end: {caret:?}");
    gestures::pointer_up(&scene, 260.0, 30.0, 1.0);
    assert_eq!(writing::pull_due(), None);
}

#[test]
fn a_long_press_of_the_app_comes_before_the_text() {
    let value = signal(TEXT.to_owned());
    let held = signal(0);
    let area = area(value).on_long_press(move || held.update(|times| *times += 1));
    let mut scene = open(area, Manner::Drops);
    down(&mut scene, [60.0, 30.0]);
    gestures::hold(0.5);
    assert_eq!(held.get(), 1);
    assert!(writing::text_input().is_none(), "the field did not take it");
}

#[test]
fn a_single_line_field_and_a_secure_one_are_selected_too() {
    for secure in [false, true] {
        let value = signal("crab mud".to_owned());
        let field = text_input(value).font_size(16.0).tint(TINT);
        let field = if secure { field.secure() } else { field };
        let mut scene = open(
            column().fill().padding(20.0).child(field.width(200.0)),
            Manner::Drops,
        );
        stay(&mut scene, point(6));
        assert_eq!(selected(), (5, 8));
        up(&mut scene, point(6));
        assert!(writing::menu().is_some() && handles(&scene).len() == 4);
    }
}

#[test]
fn handles_are_above_what_is_mounted_after_them() {
    let value = signal(TEXT.to_owned());
    let open_now = signal(false);
    let cover = show(
        move || open_now.get(),
        || row().absolute().size(300.0, 400.0).background(Rgba::WHITE),
    );
    let mut scene = open(area(value).child(cover), Manner::Drops);
    stay(&mut scene, point(6));
    up(&mut scene, point(6));
    open_now.set(true);
    flush(&mut scene);
    assert_eq!(handles(&scene).len(), 4);
}
