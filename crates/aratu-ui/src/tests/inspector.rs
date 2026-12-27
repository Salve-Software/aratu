use crate::{
    Config, Corners, Gesture, Headless, HitTest, Inspected, PanAxis, Rgba, Signal, Stack, canvas,
    column, go_back, horizontal_scroll, inspect, inspect_screen, is_over_another_screen, list,
    on_back, overlay, rich, row, run, scroll, signal, span, stack, text, text_input, touched_at,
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

fn screen_of(app: &Headless) -> Vec<Inspected> {
    inspect_screen(app.scene())
}

fn named(app: &Headless, name: &str) -> Inspected {
    let all = screen_of(app);
    let place = all.iter().position(|found| found.text == name);
    all[place.unwrap_or_else(|| panic!("no {name:?}"))].clone()
}

fn around(app: &Headless, name: &str) -> Vec<Inspected> {
    let all = screen_of(app);
    let first = all.iter().find(|found| found.text == name);
    let outward = |inner: &&Inspected| Some(&all[inner.parent?]);
    let around = std::iter::successors(first, outward);
    around.skip(1).cloned().collect()
}

#[test]
fn every_element_is_told_with_the_one_that_it_is_in() {
    let app = Headless::new(200.0, 100.0, 1.0, || {
        let page = scroll()
            .fill()
            .child(text("Near"))
            .child(row().height(500.0).shrink(0.0));
        let page = page.child(row().padding(7.0).child(text("Far")));
        let cover = overlay(|| true, || row().fill().child(text("Over all")));
        column().fill().child(page).child(cover)
    });
    let (near, far) = (named(&app, "Near"), named(&app, "Far"));
    assert_eq!(near.in_sight, Some(near.frame), "it is behind the overlay");
    assert_eq!(far.in_sight, None);
    assert!(far.frame.y > 500.0);
    let kinds = |name| {
        around(&app, name)
            .iter()
            .map(|found| found.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds("Far"), ["row", "scroll", "column"]);
    assert_eq!(around(&app, "Far")[0].padding, [7.0; 4]);
    assert!(!kinds("Over all").contains(&"scroll"));
    let sources = screen_of(&app).into_iter().map(|found| found.source);
    let lines = sources.filter(|source| source.is_some_and(|it| it.file() == file!()));
    assert!(lines.count() >= 8, "each has its line");
}

#[test]
fn the_rows_of_a_list_are_told_in_their_order() {
    let line = |index: Signal<usize>| text(move || format!("Line {}", index.get()));
    let mut app = Headless::new(200.0, 300.0, 1.0, || list(1_000, 50.0, line).fill());
    app.drag([100.0, 250.0], [100.0, 50.0], 0.1);
    app.settle();
    let all = screen_of(&app).into_iter().map(|found| found.text);
    let lines = all.filter_map(|text| text.strip_prefix("Line ")?.parse::<usize>().ok());
    let lines: Vec<usize> = lines.collect();
    assert!(lines.len() >= 6 && lines.is_sorted(), "{lines:?}");
}

#[test]
fn an_element_tells_what_it_hears() {
    let app = Headless::new(400.0, 400.0, 1.0, || {
        let plain = text("Plain");
        let held = text("Held").on_long_press(|| ()).on_tap(|| ());
        let swiped = text("Swiped").on_pan(PanAxis::Left, |_| ());
        let moved = text("Moved").on_held_pan(|_| ());
        let drawn = canvas(|_| ()).size(40.0, 40.0).on_touch(|_| ());
        column().children([plain, held, swiped, moved, drawn])
    });
    let hears = |name| named(&app, name).hears;
    assert_eq!(hears("Plain"), []);
    assert_eq!(hears("Held"), [Gesture::Tap, Gesture::LongPress]);
    assert_eq!(hears("Swiped"), [Gesture::Pan(PanAxis::Left)]);
    assert_eq!(hears("Moved"), [Gesture::HeldPan]);
    let all = screen_of(&app);
    let canvas = all.iter().find(|found| found.hears == [Gesture::Touch]);
    assert_eq!(canvas.map(|canvas| canvas.kind), Some("canvas"));
}

#[test]
fn what_is_hidden_from_readers_is_told_with_all_that_is_in_it() {
    let app = Headless::new(400.0, 400.0, 1.0, || {
        let decoration = row().child(text("Wave")).accessibility_hidden();
        column().child(text("Tide")).child(decoration)
    });
    assert_eq!(app.read(), ["Tide"]);
    assert!(!named(&app, "Tide").is_hidden_from_readers);
    assert!(named(&app, "Wave").is_hidden_from_readers);
    let id = app.find("Tide").map(|read| read.id);
    assert_eq!(Some(named(&app, "Tide").id), id, "the same as for a reader");
}

#[test]
fn a_text_tells_how_much_of_it_is_shown_and_where() {
    let app = Headless::new(100.0, 400.0, 1.0, || {
        let long = "Sideways again and again, until the tide is back";
        let cut = text(long).max_lines(1);
        let whole = text(format!("{long}.")).height(20.0).shrink(0.0);
        column().fill().child(text("Tide")).child(cut).child(whole)
    });
    let tide = named(&app, "Tide");
    assert_eq!((tide.cut_at, tide.looks.lines.len()), (None, 1));
    let cut = named(&app, "Sideways again and again, until the tide is back");
    let shown = &cut.text[..cut.cut_at.expect("it is too long")];
    assert!(
        "Sideways again".starts_with(shown.trim_end()) && shown.len() > 5,
        "{shown}"
    );
    let past = named(&app, "Sideways again and again, until the tide is back.");
    assert_eq!((past.cut_at, past.frame.h), (None, 20.0));
    let lines = &past.looks.lines;
    let end = lines.last().map(|line| line.ink.y + line.ink.h);
    assert!(end > Some(past.frame.y + 40.0), "it goes past its box");
    let starts = lines.iter().map(|line| &past.text[line.start..]);
    let firsts: Vec<&str> = starts.filter_map(|rest| rest.split(' ').next()).collect();
    assert_eq!(firsts[..2], ["Sideways", "again"]);
}

#[test]
fn a_line_tells_its_letters_and_each_of_their_colors() {
    const SEA: Rgba = Rgba::hex(0x1d4e57);
    let app = Headless::new(400.0, 100.0, 1.0, || {
        let words = rich(vec![span("Low "), span("tide").color(SEA)]);
        let faded = row().opacity(0.5).child(text("Wave"));
        let done = rich(vec![span("Fill the bottles and the thermos").strike()]);
        let page = column().padding(20.0).child(words).child(faded);
        page.child(done.width(100.0))
    });
    let words = named(&app, "Low tide");
    let colors: Vec<_> = words.looks.lines.iter().map(|line| line.color).collect();
    assert_eq!(colors, [Some(Rgba::BLACK), Some(SEA)]);
    let [low, tide] = words.looks.lines[..] else {
        panic!("a part for each color");
    };
    assert!(low.ink.x >= 20.0 && low.ink.x + low.ink.w <= tide.ink.x);
    assert!(low.ink.h < words.frame.h, "the ink, and not the line");
    let faded = named(&app, "Wave").looks.lines[0].color;
    assert_eq!(faded, Some(Rgba::BLACK.with_opacity(0.5)));
    let done = named(&app, "Fill the bottles and the thermos");
    let starts: Vec<usize> = done.looks.lines.iter().map(|line| line.start).collect();
    assert_eq!(starts, [0, 9, 21], "the line through each is a part of it");
}

#[test]
fn what_hides_another_is_on_a_higher_level() {
    let app = Headless::new(400.0, 100.0, 1.0, || {
        let menu = column().absolute().left(0.0).top(0.0).size(200.0, 60.0);
        let menu = menu.background(Rgba::WHITE).radius(8.0);
        let menu = menu.corners(Corners::BOTTOM).child(text("Delete"));
        let veil = row().absolute().inset(0.0);
        let veil = veil.background(Rgba::BLACK.with_opacity(0.4));
        column().child(text("Low tide")).child(menu).child(veil)
    });
    let menu = &around(&app, "Delete")[0];
    assert!(menu.is_absolute && menu.looks.is_box && menu.looks.may_hide);
    assert_eq!(menu.looks.radii, [0.0, 0.0, 8.0, 8.0]);
    let [under, over] = ["Low tide", "Delete"].map(|name| named(&app, name).looks.level);
    assert!(under < menu.looks.level && menu.looks.level <= over);
    let all = screen_of(&app);
    let veil = all.last().expect("the veil");
    assert!(
        veil.looks.is_box && !veil.looks.may_hide,
        "one looks through it"
    );
    assert!(!all[0].looks.is_box, "it paints nothing");
}

#[test]
fn a_field_tells_where_its_caret_is() {
    let mut app = Headless::new(400.0, 100.0, 1.0, || {
        let field = text_input(signal(String::new())).height(40.0);
        column().padding(20.0).child(field.placeholder("Name"))
    });
    let caret = |app: &Headless| screen_of(app).into_iter().find_map(|found| found.caret);
    assert_eq!(caret(&app), None);
    app.tap("Name");
    let first = caret(&app).expect("the field is written in");
    app.type_text("Santos");
    let next = caret(&app).expect("the field is written in");
    assert!(
        first.x >= 20.0 && next.x > first.x + 20.0,
        "{first:?} {next:?}"
    );
}

#[test]
fn an_open_dialog_leaves_the_others_behind() {
    let is_open = signal(false);
    let mut app = Headless::new(400.0, 300.0, 1.0, move || {
        let question = || column().accessibility_modal().child(text("Delete it?"));
        let dialog = overlay(move || is_open.get(), question);
        column().child(text("Santos")).child(dialog)
    });
    assert!(!named(&app, "Santos").is_behind_modal);
    is_open.set(true);
    app.settle();
    assert!(named(&app, "Santos").is_behind_modal);
    assert!(!named(&app, "Delete it?").is_behind_modal);
}

#[test]
fn a_finger_finds_what_is_over_the_others() {
    let app = Headless::new(400.0, 300.0, 1.0, || {
        let button = text("Send").size(100.0, 50.0).on_tap(|| ());
        let badge = text("3").absolute().left(0.0).top(0.0).size(20.0, 20.0);
        let badge = badge.background(Rgba::WHITE);
        let glass = row().absolute().inset(0.0).background(Rgba::BLACK);
        let glass = glass.hit_test(HitTest::Nothing);
        column().child(button).child(badge).child(glass)
    });
    let found = |x: f32| touched_at(app.scene(), [x, 10.0]);
    assert_eq!(found(50.0), Some(named(&app, "Send").id));
    assert_eq!(found(10.0), Some(named(&app, "3").id));
}

#[test]
fn a_scroll_element_tells_how_far_it_goes_and_whether_a_finger_moves_it() {
    let position = signal(30.0);
    let app = Headless::new(100.0, 100.0, 1.0, move || {
        let space = || row().size(300.0, 400.0).shrink(0.0);
        let page = scroll().size(100.0, 60.0).position(position).child(space());
        let shelf = horizontal_scroll()
            .size(100.0, 40.0)
            .scroll_locked(true)
            .child(space());
        column().child(page.shrink(0.0)).child(shelf.shrink(0.0))
    });
    let all = screen_of(&app).into_iter().filter_map(|found| found.scroll);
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

#[test]
fn a_screen_over_another_one_is_told_from_a_state_that_back_ends() {
    let (screens, is_choosing) = (Stack::new(1), signal(false));
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        stack(screens, move |number| {
            on_back(is_choosing, move || is_choosing.set(false));
            column().child(text(format!("Screen {number}")))
        })
    });
    assert!(!is_over_another_screen());
    screens.push(2);
    app.settle();
    assert!(is_over_another_screen());
    is_choosing.set(true);
    app.settle();
    assert!(!is_over_another_screen(), "back ends the choice first");
    assert!(go_back() && is_over_another_screen());
}
