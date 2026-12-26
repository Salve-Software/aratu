use std::time::{Duration, Instant};

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{EditState, Key, Modifiers};

use crate::host::handles::HandleStyle;
use crate::host::{baking, flush, gestures, testing, text_input};
use crate::{
    Element, Signal, column, fling, mount, row, scroll, show, signal, text_area, text_input,
};

const TEXT: &str = "The crabs climb the roots when the tide comes in, and come down to eat \
                    when it leaves the mud to the sun and to them.";
const TINT: Rgba = Rgba::rgb(0, 90, 200);
const VIEW: (f32, f32) = (300.0, 400.0);

fn flush(scene: &mut Scene) {
    flush::flush(scene, VIEW.0, VIEW.1, 1.0);
}

fn open(root: Element, manner: HandleStyle) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    testing::set_handle_style(manner);
    scene
}

fn area(value: Signal<String>) -> Element {
    let area = text_area(value).font_size(16.0).line_height(20.0);
    column().fill().padding(20.0).child(area.tint(TINT))
}

fn opened(manner: HandleStyle) -> (Scene, Signal<String>) {
    let value = signal(TEXT.to_owned());
    (open(area(value), manner), value)
}

fn point(byte: usize) -> [f32; 2] {
    let caret = testing::caret_at(byte);
    [caret.x, caret.y + caret.h / 2.0]
}

fn drop_of(byte: usize, side: f32) -> [f32; 2] {
    let caret = testing::caret_at(byte);
    [caret.x + side * 11.0, caret.y + caret.h + 11.0]
}

fn down(scene: &mut Scene, [x, y]: [f32; 2]) {
    testing::pointer_down(scene, x, y, true, 0.0);
    flush(scene);
}

fn moved(scene: &mut Scene, [x, y]: [f32; 2]) {
    testing::pointer_move(x, y, 0.8);
    flush(scene);
}

fn up(scene: &mut Scene, [x, y]: [f32; 2]) -> bool {
    let lifted = testing::pointer_up(scene, x, y, 0.9);
    flush(scene);
    lifted.focuses_field
}

fn stay(scene: &mut Scene, at: [f32; 2]) {
    down(scene, at);
    assert_eq!(gestures::next_long_press(), Some(0.5));
    gestures::fire_long_presses(0.5);
    flush(scene);
}

fn selected() -> (usize, usize) {
    let state = text_input::text_input()
        .expect("a field has the focus")
        .state;
    (state.anchor, state.cursor)
}

fn word(of: &str) -> (usize, usize) {
    let start = TEXT.find(of).expect("a word of the text");
    (start, start + of.len())
}

fn handles(scene: &Scene) -> Vec<Rect> {
    let top = &scene[*scene.order().last().expect("a layer")];
    let quads = top.quads.rects().iter().zip(top.quads.styles());
    let shown = quads.filter(|(rect, style)| rect.w > 0.0 && style.fill == TINT);
    let place = top.placement().transform;
    if top.hit_testable() {
        Vec::new()
    } else {
        shown.map(|(rect, _)| place.bounds(*rect)).collect()
    }
}

#[test]
fn a_finger_that_stays_selects_the_word_under_it() {
    let (mut scene, _) = opened(HandleStyle::Drops);
    let (start, end) = word("crabs");
    stay(&mut scene, point(start + 2));

    assert_eq!(selected(), (start, end));
    assert_eq!(text_input::menu(), None, "not before it lifts");
    assert_eq!(handles(&scene).len(), 4, "a circle and a corner each");
    assert!(up(&mut scene, point(start + 2)), "the keyboard comes");

    let [left, right] = [start, end].map(testing::caret_at);
    let menu = text_input::menu().expect("a menu over the word");
    let drops = 22.0;
    assert_eq!(menu, [left.x, left.y, right.x - left.x, 20.0 + drops]);
    assert_eq!(selected(), (start, end), "lifting is no tap");
    let input = text_input::text_input().expect("a field has the focus");
    assert_eq!(input.menu, Some(menu));
}

#[test]
fn a_finger_that_stays_and_moves_adds_what_it_passes() {
    let (mut scene, _) = opened(HandleStyle::Drops);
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
    assert!(text_input::menu().is_some());
}

#[test]
fn a_handle_pulls_its_end_and_goes_past_the_other() {
    let (mut scene, _) = opened(HandleStyle::Drops);
    let (start, end) = word("climb");
    stay(&mut scene, point(start + 1));
    up(&mut scene, point(start + 1));

    let grabbed = drop_of(end, 1.0);
    down(&mut scene, grabbed);
    assert_eq!(
        text_input::menu(),
        None,
        "away while the finger has a handle"
    );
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
    let menu = text_input::menu().expect("back with the finger up");
    assert_eq!(menu[0], testing::caret_at(4).x);

    let first = drop_of(4, -1.0);
    down(&mut scene, first);
    moved(&mut scene, [first[0] - 300.0, first[1]]);
    assert_eq!(selected(), (start, 0), "the other handle, by its end");
}

#[test]
fn the_first_handle_pulls_the_first_end() {
    let (mut scene, _) = opened(HandleStyle::Drops);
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
    let mut scene = open(area(signal("漢字".repeat(40))), HandleStyle::Drops);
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
    let (mut scene, _) = opened(HandleStyle::Drops);
    let mut rows = std::collections::BTreeSet::new();
    let words = TEXT.split_whitespace().scan(0, |from, word| {
        let start = *from + TEXT[*from..].find(word).expect("a word of the text");
        *from = start + word.len();
        Some(start)
    });
    for start in words {
        text_input::leave_field();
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
    let (mut scene, _) = opened(HandleStyle::Drops);
    let at = point(12);
    down(&mut scene, at);
    assert!(up(&mut scene, at));

    assert_eq!(selected(), (12, 12));
    assert_eq!(text_input::menu(), None);
    let drop = handles(&scene);
    assert_eq!(drop.len(), 2, "one drop, turned to hang from the caret");
    let caret = testing::caret_at(12);
    let middle = drop[0].x + drop[0].w / 2.0;
    assert!((middle - caret.x).abs() < 1.0, "{drop:?} under {caret:?}");

    let handle = [caret.x, caret.y + caret.h + 15.0];
    down(&mut scene, handle);
    up(&mut scene, handle);
    let menu = text_input::menu().expect("paste, at least");
    assert_eq!([menu[0], menu[1]], [caret.x, caret.y]);
    down(&mut scene, handle);
    up(&mut scene, handle);
    assert_eq!(text_input::menu(), None, "and away with another");

    down(&mut scene, handle);
    moved(&mut scene, [handle[0] + 40.0, handle[1]]);
    up(&mut scene, [handle[0] + 40.0, handle[1]]);
    assert!(selected().0 > 12, "it takes the caret along");
    assert_eq!(text_input::menu(), None);
}

#[test]
fn on_ios_a_finger_that_stays_takes_the_caret_along() {
    let (mut scene, _) = opened(HandleStyle::Pins);
    stay(&mut scene, point(6));
    assert_eq!(selected(), (6, 6));
    moved(&mut scene, point(20));
    assert_eq!(selected(), (20, 20));
    assert_eq!(handles(&scene), [], "a caret has no handle there");
    let loupe = || {
        text_input::text_input()
            .expect("a field has the focus")
            .loupe
    };
    assert_eq!(loupe(), text_input::caret().0, "a loupe over the caret");
    up(&mut scene, point(20));
    assert_eq!((loupe(), text_input::menu()), (None, None));

    let mut tap = |at: f64| {
        let [x, y] = point(20);
        testing::pointer_down(&mut scene, x, y, true, at);
        testing::pointer_up(&scene, x, y, at + 0.1);
        text_input::menu().is_some()
    };
    assert!(tap(5.0), "a tap on the caret brings the menu");
    assert!(!tap(10.0), "and puts it away");
}

#[test]
fn on_ios_a_finger_that_stays_in_an_empty_field_leaves_the_menu() {
    let mut scene = open(area(signal(String::new())), HandleStyle::Pins);
    stay(&mut scene, point(0));
    assert_eq!(text_input::menu(), None);
    up(&mut scene, point(0));
    assert!(text_input::menu().is_some(), "there may be what to paste");
}

#[test]
fn on_ios_a_tap_in_a_word_puts_the_caret_at_its_end() {
    let (mut scene, _) = opened(HandleStyle::Pins);
    let mut time = 0.0;
    let mut caret_after_tap = |byte: usize| {
        let [x, y] = point(byte);
        time += 10.0;
        testing::pointer_down(&mut scene, x, y, true, time);
        testing::pointer_up(&scene, x, y, time + 0.1);
        flush(&mut scene);
        selected()
    };
    let (start, end) = word("climb");
    for byte in start..=end {
        let edge = if byte <= start + 1 { start } else { end };
        assert_eq!(caret_after_tap(byte), (edge, edge), "a tap at {byte}");
    }
    let last = TEXT.len();
    assert_eq!(caret_after_tap(last), (last, last), "after the full stop");
}

#[test]
fn two_taps_select_a_word_between_pins() {
    let (mut scene, _) = opened(HandleStyle::Pins);
    let (start, end) = word("crabs");
    for _ in 0..2 {
        down(&mut scene, point(start + 2));
        up(&mut scene, point(start + 2));
    }
    assert_eq!(selected(), (start, end));
    assert!(text_input::menu().is_some());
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
        |_| text_input::type_text("a"),
        |_| text_input::key(Key::Right, Modifiers::default()),
        |_| text_input::compose("á"),
        |scene| {
            testing::pointer_down(scene, 60.0, 30.0, false, 3.0);
            testing::pointer_up(scene, 60.0, 30.0, 3.1);
        },
    ];
    for (at, act) in acts.into_iter().enumerate() {
        let (mut scene, _) = opened(HandleStyle::Drops);
        stay(&mut scene, point(6));
        up(&mut scene, point(6));
        assert_eq!(handles(&scene).len(), 4);
        act(&mut scene);
        flush(&mut scene);
        assert_eq!(
            (handles(&scene).len(), text_input::menu()),
            (0, None),
            "act {at}"
        );
    }
}

#[test]
fn what_the_menu_selects_keeps_the_handles_and_the_menu() {
    let (mut scene, value) = opened(HandleStyle::Drops);
    stay(&mut scene, point(6));
    up(&mut scene, point(6));
    text_input::close_menu();
    assert_eq!(text_input::menu(), None);

    let all = |text: &str| EditState {
        text: text.to_owned(),
        anchor: 0,
        cursor: text.len(),
        composing: None,
    };
    text_input::restore(all(TEXT));
    flush(&mut scene);
    assert_eq!(selected(), (0, TEXT.len()));
    assert_eq!(handles(&scene).len(), 4);
    let menu = text_input::menu().expect("cut and copy now");
    let of_field_and_caret = [20.0, 260.0 + 2.0];
    assert_eq!([menu[0], menu[2]], of_field_and_caret);

    text_input::restore(all("cut"));
    flush(&mut scene);
    assert_eq!(value.get(), "cut");
    assert_eq!((handles(&scene).len(), text_input::menu()), (0, None));
}

#[test]
fn an_end_out_of_sight_has_no_handle_and_a_page_that_moves_no_menu() {
    let value = signal([TEXT; 6].join("\n"));
    let position = signal(0.0);
    let area = text_area(value).font_size(16.0).line_height(20.0);
    let page = scroll().fill().position(position).child(area.tint(TINT));
    let mut scene = open(page.padding(20.0), HandleStyle::Drops);
    stay(&mut scene, point(6));
    moved(&mut scene, point(TEXT.len() + 10));
    up(&mut scene, point(TEXT.len() + 10));
    assert_eq!(handles(&scene).len(), 4);

    down(&mut scene, [150.0, 300.0]);
    moved(&mut scene, [150.0, 280.0]);
    moved(&mut scene, [150.0, 240.0]);
    assert_eq!(text_input::menu(), None, "the finger scrolls");
    assert_eq!(
        handles(&scene).len(),
        2,
        "the first end is above the window"
    );
    up(&mut scene, [150.0, 240.0]);
    gestures::pointer_cancel(1.0);
    assert!(position.get() > 20.0);
    while testing::coast(0.1) {
        flush(&mut scene);
    }
    flush(&mut scene);
    let menu = text_input::menu().expect("over what is seen of the selection");
    assert_eq!(menu[1], 0.0, "from the top of the window: {menu:?}");
}

#[test]
fn a_page_that_glides_by_itself_shows_no_handles_until_it_rests() {
    let value = signal([TEXT; 9].join("\n"));
    let position = signal(0.0);
    let area = text_area(value).font_size(16.0).line_height(20.0);
    let page = scroll().fill().position(position).child(area.tint(TINT));
    let mut scene = open(page.padding(20.0), HandleStyle::Pins);
    let word = point(TEXT.len() + 10);
    for _ in 0..2 {
        down(&mut scene, word);
        up(&mut scene, word);
    }
    assert_eq!(handles(&scene).len(), 4);

    fling(position, 200.0);
    testing::coast(0.0);
    assert!((0..4).any(|_| baking::bake(&mut scene)), "baked");
    assert_eq!((handles(&scene).len(), text_input::menu()), (0, None));
    testing::pass(Duration::from_secs(20));
    baking::update_signals(Instant::now());
    flush(&mut scene);
    assert!(position.get() > 10.0);
    assert_eq!(handles(&scene).len(), 4);
    assert!(text_input::menu().is_some());
}

fn rest(scene: &mut Scene, times: u32) {
    let now = Instant::now();
    for time in 1..=times {
        text_input::autoscroll(now + Duration::from_millis(100) * time);
        flush(scene);
    }
}

#[test]
fn a_selection_goes_on_while_the_finger_rests_at_an_edge() {
    let lines = (0..60).map(|line| format!("{line:02} crabs"));
    let value = signal(lines.collect::<Vec<_>>().join("\n"));
    let field = text_area(value).font_size(16.0).line_height(20.0);
    let area = column().fill().padding(20.0).child(field.max_lines(6));
    let mut scene = open(area, HandleStyle::Drops);
    let row = |byte: usize| byte / "00 crabs\n".len();
    stay(&mut scene, point(9 + 4));
    assert_eq!(selected(), (12, 17));

    moved(&mut scene, [60.0, 70.0]);
    assert_eq!(
        (row(selected().1), text_input::next_autoscroll()),
        (2, None),
        "well inside"
    );
    moved(&mut scene, [60.0, 135.0]);
    assert_eq!(row(selected().1), 5, "the last row that shows");
    assert!(text_input::next_autoscroll().is_some());
    rest(&mut scene, 10);
    assert_eq!((selected().0, row(selected().1)), (12, 15));
    let caret = text_input::caret().0.expect("a caret");
    assert!(
        caret[1] > 100.0 && caret[1] < 140.0,
        "it stays in sight: {caret:?}"
    );

    moved(&mut scene, [60.0, 24.0]);
    rest(&mut scene, 30);
    assert_eq!(row(selected().1), 0, "and back, past where it began");
    moved(&mut scene, [60.0, 80.0]);
    assert_eq!(text_input::next_autoscroll(), None);
    moved(&mut scene, [60.0, 135.0]);
    up(&mut scene, [60.0, 135.0]);
    assert_eq!(text_input::next_autoscroll(), None, "the finger is up");
}

#[test]
fn a_mouse_that_selects_past_the_end_of_a_field_scrolls_it() {
    let value = signal("many crabs in a line ".repeat(8));
    let field = text_input(value).font_size(16.0).width(200.0);
    let mut scene = open(
        column().fill().padding(20.0).child(field),
        HandleStyle::Drops,
    );
    testing::pointer_down(&mut scene, 40.0, 30.0, false, 0.0);
    flush(&mut scene);
    moved(&mut scene, [260.0, 30.0]);
    let (start, before) = selected();
    rest(&mut scene, 20);
    let (anchor, after) = selected();
    assert_eq!(anchor, start);
    assert!(after >= before + 20, "{before} to {after}");
    let caret = text_input::caret().0.expect("a caret");
    assert!((200.0..222.0).contains(&caret[0]), "at its end: {caret:?}");
    testing::pointer_up(&scene, 260.0, 30.0, 1.0);
    assert_eq!(text_input::next_autoscroll(), None);
}

#[test]
fn a_long_press_of_the_app_comes_before_the_text() {
    let value = signal(TEXT.to_owned());
    let held = signal(0);
    let area = area(value).on_long_press(move || held.update(|times| *times += 1));
    let mut scene = open(area, HandleStyle::Drops);
    down(&mut scene, [60.0, 30.0]);
    gestures::fire_long_presses(0.5);
    assert_eq!(held.get(), 1);
    assert!(
        text_input::text_input().is_none(),
        "the field did not take it"
    );
}

#[test]
fn a_single_line_field_and_a_secure_one_are_selected_too() {
    for secure in [false, true] {
        let value = signal("crab mud".to_owned());
        let field = text_input(value).font_size(16.0).tint(TINT);
        let field = if secure { field.secure() } else { field };
        let word = if secure { (0, 8) } else { (5, 8) };
        let mut scene = open(
            column().fill().padding(20.0).child(field.width(200.0)),
            HandleStyle::Drops,
        );
        stay(&mut scene, point(6));
        assert_eq!(selected(), word);
        up(&mut scene, point(6));
        assert!(text_input::menu().is_some() && handles(&scene).len() == 4);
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
    let mut scene = open(area(value).child(cover), HandleStyle::Drops);
    stay(&mut scene, point(6));
    up(&mut scene, point(6));
    open_now.set(true);
    flush(&mut scene);
    assert_eq!(handles(&scene).len(), 4);
}
