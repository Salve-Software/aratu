use crate::{
    Config, Gesture, Headless, Inspected, PanAxis, Signal, canvas, column, horizontal_scroll,
    inspect, inspect_screen, list, overlay, row, run, scroll, signal, text,
};

fn kinds_at(x: f32, y: f32) -> Vec<&'static str> {
    inspect(x, y).iter().map(|found| found.kind).collect()
}

#[test]
fn an_element_that_only_clips_is_not_one_that_scrolls() {
    let _app = Headless::new(400.0, 400.0, 1.0, || {
        let cut = row().size(200.0, 100.0).clip().child(text("Tide"));
        let page = scroll().size(200.0, 100.0).child(text("Waves"));
        column().child(cut).child(page)
    });
    assert_eq!(kinds_at(5.0, 5.0), ["column", "row", "text"]);
    assert_eq!(kinds_at(5.0, 105.0), ["column", "scroll", "text"]);
}

#[test]
fn the_content_of_a_list_is_where_it_is_however_far_it_scrolled() {
    let position = signal(0.0);
    let line = |index: Signal<usize>| text(move || format!("Line {}", index.get()));
    let rows = move || list(10_000, 50.0, line).fill().position(position);
    let mut app = Headless::launch(move || run(Config::default(), rows));
    for scrolled in [0.0, 1_000.0, 100_000.0, 400_000.0] {
        position.set(scrolled);
        app.settle();
        let path = inspect(100.0, 420.0);
        let [_list, content, line] = &path[..] else {
            panic!("a list, its content and a line: {path:?}");
        };
        assert_eq!(f64::from(content.frame.y), -scrolled);
        assert_eq!(content.frame.h, 500_000.0);
        let number = (scrolled + 420.0) as usize / 50;
        assert_eq!(line.text, format!("Line {number}"));
        assert_eq!(f64::from(line.frame.y), (number * 50) as f64 - scrolled);
    }
}

fn named(name: &str) -> Inspected {
    let all = inspect_screen();
    let place = all.iter().position(|found| found.text == name);
    all[place.unwrap_or_else(|| panic!("no {name:?}"))].clone()
}

fn around(name: &str) -> Vec<Inspected> {
    let all = inspect_screen();
    let first = all.iter().find(|found| found.text == name);
    let outward = |inner: &&Inspected| Some(&all[inner.parent?]);
    let around = std::iter::successors(first, outward);
    around.skip(1).cloned().collect()
}

#[test]
fn every_element_is_told_with_the_one_that_it_is_in() {
    let _app = Headless::new(200.0, 100.0, 1.0, || {
        let page = scroll()
            .fill()
            .child(text("Near"))
            .child(row().height(500.0).shrink(0.0));
        let page = page.child(row().padding(7.0).child(text("Far")));
        let cover = overlay(|| true, || row().fill().child(text("Over all")));
        column().fill().child(page).child(cover)
    });
    let (near, far) = (named("Near"), named("Far"));
    assert_eq!(near.in_sight, Some(near.frame), "it is behind the overlay");
    assert_eq!(far.in_sight, None);
    assert!(far.frame.y > 500.0);
    let kinds = |name| {
        around(name)
            .iter()
            .map(|found| found.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds("Far"), ["row", "scroll", "column"]);
    assert_eq!(around("Far")[0].padding, [7.0; 4]);
    assert!(!kinds("Over all").contains(&"scroll"));
    let sources = inspect_screen().into_iter().map(|found| found.source);
    let lines = sources.filter(|source| source.is_some_and(|it| it.file() == file!()));
    assert!(lines.count() >= 8, "each has its line");
}

#[test]
fn the_rows_of_a_list_are_told_in_their_order() {
    let line = |index: Signal<usize>| text(move || format!("Line {}", index.get()));
    let mut app = Headless::new(200.0, 300.0, 1.0, || list(1_000, 50.0, line).fill());
    app.drag([100.0, 250.0], [100.0, 50.0], 0.1);
    app.settle();
    let all = inspect_screen().into_iter().map(|found| found.text);
    let lines = all.filter_map(|text| text.strip_prefix("Line ")?.parse::<usize>().ok());
    let lines: Vec<usize> = lines.collect();
    assert!(lines.len() >= 6 && lines.is_sorted(), "{lines:?}");
}

#[test]
fn an_element_tells_what_it_hears() {
    let _app = Headless::new(400.0, 400.0, 1.0, || {
        let plain = text("Plain");
        let held = text("Held").on_long_press(|| ()).on_tap(|| ());
        let swiped = text("Swiped").on_pan(PanAxis::Left, |_| ());
        let moved = text("Moved").on_held_pan(|_| ());
        let drawn = canvas(|_| ()).size(40.0, 40.0).on_touch(|_| ());
        column().children([plain, held, swiped, moved, drawn])
    });
    let hears = |name| named(name).hears;
    assert_eq!(hears("Plain"), []);
    assert_eq!(hears("Held"), [Gesture::Tap, Gesture::LongPress]);
    assert_eq!(hears("Swiped"), [Gesture::Pan(PanAxis::Left)]);
    assert_eq!(hears("Moved"), [Gesture::HeldPan]);
    let all = inspect_screen();
    assert!(all.iter().any(|found| found.hears == [Gesture::Touch]));
}

#[test]
fn what_is_hidden_from_readers_is_told_with_all_that_is_in_it() {
    let app = Headless::new(400.0, 400.0, 1.0, || {
        let decoration = row().child(text("Wave")).accessibility_hidden();
        column().child(text("Tide")).child(decoration)
    });
    assert_eq!(app.read(), ["Tide"]);
    assert!(!named("Tide").is_hidden_from_readers);
    assert!(named("Wave").is_hidden_from_readers);
    let id = app.find("Tide").map(|read| read.id);
    assert_eq!(Some(named("Tide").id), id, "the same as for a reader");
}

#[test]
fn a_text_tells_how_much_of_it_is_shown_and_where() {
    let _app = Headless::new(100.0, 400.0, 1.0, || {
        let long = "Sideways again and again, until the tide is back";
        let cut = text(long).max_lines(1);
        let whole = text(format!("{long}.")).height(20.0).shrink(0.0);
        column().fill().child(text("Tide")).child(cut).child(whole)
    });
    assert_eq!(named("Tide").cut_at, None);
    let cut = named("Sideways again and again, until the tide is back");
    let shown = &cut.text[..cut.cut_at.expect("it is too long")];
    assert!(
        "Sideways again".starts_with(shown.trim_end()) && shown.len() > 5,
        "{shown}"
    );
    let past = named("Sideways again and again, until the tide is back.");
    assert_eq!((past.cut_at, past.frame.h), (None, 20.0));
    let letters = past.letters.expect("those of a text");
    assert!(letters.h > 40.0, "its lines go past the box: {letters:?}");
}

#[test]
fn a_scroll_element_tells_how_far_it_goes_and_whether_a_finger_moves_it() {
    let position = signal(30.0);
    let _app = Headless::new(100.0, 100.0, 1.0, move || {
        let space = || row().size(300.0, 400.0).shrink(0.0);
        let page = scroll().size(100.0, 60.0).position(position).child(space());
        let shelf = horizontal_scroll()
            .size(100.0, 40.0)
            .scroll_locked(true)
            .child(space());
        column().child(page.shrink(0.0)).child(shelf.shrink(0.0))
    });
    let all = inspect_screen()
        .into_iter()
        .filter_map(|found| found.scroll);
    let all: Vec<_> = all.collect();
    let ways = |at: usize| {
        let ways = all[at].ways.iter();
        ways.map(|way| (way.horizontal, way.scrolled, way.extent))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (ways(0), all[0].is_locked),
        (vec![(false, 30.0, 340.0)], false)
    );
    assert_eq!(
        (ways(1), all[1].is_locked),
        (vec![(true, 0.0, 200.0)], true)
    );
}
