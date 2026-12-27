//! Controls for a user who asked for less motion: they fade in their place, and follow only a finger.

use aratu_components::{
    ButtonKind, Dialog, SheetLook, checkbox, context_menu, dialog, list_row, refreshable,
    segmented, sheet, spinner, swipe_action, swipeable, switch, theme, toast,
};
use aratu_ui::{
    Element, Headless, Insets, Preferences, Rgba, Signal, column, list, row, safe_area, signal,
    text,
};

use crate::ink::{Pixel, frame, middle};
use crate::phone::{USUAL, open};

const FRAME: f64 = 1.0 / 60.0;
const INK: Rgba = Rgba::rgb(200, 0, 200);

fn calm(root: impl FnOnce() -> Element + 'static) -> Headless {
    Headless::set_preferences(Preferences {
        reduced_motion: true,
        ..Preferences::NONE
    });
    let mut app = open(USUAL, root);
    Headless::set_preferences(Preferences::NONE);
    app.set_display_scale(1.0);
    app
}

fn pixel_at(app: &mut Headless, at: [f32; 2]) -> Pixel {
    let picture = app.picture();
    let [column, row] = at.map(|place| place as usize);
    let at = (row * picture.width() as usize + column) * 4;
    picture.pixels()[at..at + 4].try_into().expect("four bytes")
}

// The part of a row of pixels that has the color of the theme.
fn accented(app: &mut Headless, [x, y, width, height]: [f32; 4]) -> Vec<bool> {
    let picture = app.picture();
    let accent = theme::accent().0;
    let places = (y as usize..(y + height) as usize)
        .flat_map(|down| (x as usize..(x + width) as usize).map(move |across| [across, down]));
    let is_accent = |[across, down]: [usize; 2]| {
        let at = (down * picture.width() as usize + across) * 4;
        picture.pixels()[at..at + 4] == accent
    };
    places.map(is_accent).collect()
}

fn note(words: &'static str) -> Element {
    row().height(100.0).background(INK).child(text(words))
}

// Where something is and the color of a point, in each frame until all of it rests.
fn watch(app: &mut Headless, name: &str, at: [f32; 2]) -> Vec<(Option<[f32; 4]>, Pixel)> {
    let mut seen = Vec::new();
    for _ in 0..60 {
        app.advance(FRAME);
        let place = app.find(name).map(|found| found.frame);
        seen.push((place, pixel_at(app, at)));
        if !app.is_moving() {
            return seen;
        }
    }
    panic!("{name} moves for too long");
}

fn expect_a_fade(seen: &[(Option<[f32; 4]>, Pixel)], place: [f32; 4], from: Pixel, to: Pixel) {
    for (now, _) in seen {
        assert!(now.is_none_or(|now| now == place), "{now:?} not {place:?}");
    }
    let greens: Vec<u8> = seen.iter().map(|(_, pixel)| pixel[1]).collect();
    let (from, to) = (from[1], to[1]);
    let between = greens
        .iter()
        .filter(|green| **green != from && **green != to);
    assert!(between.count() > 4, "from {from} to {to}: {greens:?}");
    let is_steady = if to < from {
        greens.is_sorted_by(|one, other| one >= other)
    } else {
        greens.is_sorted()
    };
    assert!(is_steady, "from {from} to {to}: {greens:?}");
    assert!(greens[greens.len() - 1].abs_diff(to) <= 2, "{greens:?}");
}

fn expect_it_fades(app: &mut Headless, name: &str, is_open: Signal<bool>) {
    is_open.set(true);
    app.settle();
    let place = frame(app, name);
    let at = [place[0] + place[2] + 30.0, place[1] + place[3] / 2.0];
    let there = pixel_at(app, at);
    is_open.set(false);
    app.settle();
    let away = pixel_at(app, at);
    assert_ne!(there, away);
    is_open.set(true);
    expect_a_fade(&watch(app, name, at), place, away, there);
    is_open.set(false);
    expect_a_fade(&watch(app, name, at), place, there, away);
    assert_eq!(app.find(name).map(|found| found.frame), None);
}

fn question(is_open: Signal<bool>) -> Dialog {
    dialog(is_open, "Delete it?").action("Delete", ButtonKind::Danger, || {})
}

#[test]
fn a_dialog_and_a_sheet_fade_in_their_place() {
    let [asks, shows, floats] = [(); 3].map(|()| signal(false));
    let mut app = calm(move || {
        let floating = sheet(floats, || note("Floating")).look(SheetLook::FLOATING);
        column()
            .fill()
            .child(question(asks))
            .child(sheet(shows, || note("Options")))
            .child(floating.stops([0.4, 1.0]))
    });
    expect_it_fades(&mut app, "Delete it?", asks);
    expect_it_fades(&mut app, "Options", shows);
    expect_it_fades(&mut app, "Floating", floats);
}

#[test]
fn a_menu_and_a_toast_fade_in_their_place() {
    let message = signal(None);
    let mut app = calm(move || {
        let held = context_menu(note("Hold me")).item("Copy", || {});
        let page = column().padding_edges(safe_area).child(held);
        page.child(toast(message))
    });
    app.press([100.0, 100.0]);
    app.advance(0.6);
    app.lift();
    app.settle();
    let place = frame(&app, "Copy");
    let at = [place[0] + place[2] - 20.0, place[1] + 6.0];
    let there = pixel_at(&mut app, at);
    app.go_back();
    let gone = watch(&mut app, "Copy", at);
    let away = pixel_at(&mut app, at);
    expect_a_fade(&gone, place, there, away);

    message.set(Some("Saved"));
    app.settle();
    let place = frame(&app, "Saved");
    let at = [place[0] - 8.0, middle(place)[1]];
    let there = pixel_at(&mut app, at);
    message.set(None);
    let gone = watch(&mut app, "Saved", at);
    let away = pixel_at(&mut app, at);
    expect_a_fade(&gone, place, there, away);
}

#[test]
fn a_sheet_follows_a_finger_and_goes_on_from_it() {
    let is_open = signal(true);
    let content = || column().height(300.0).child(note("Options"));
    let mut app = calm(move || column().fill().child(sheet(is_open, content)));
    app.settle();
    let place = frame(&app, "Options");
    let [x, y] = middle(place);
    let color = pixel_at(&mut app, [x + 80.0, y]);

    app.press([x, y]);
    app.move_finger([x, y + 60.0], 0.2);
    let down = frame(&app, "Options")[1] - place[1];
    assert!((40.0..=60.0).contains(&down), "{down}");
    assert_eq!(
        pixel_at(&mut app, [x + 80.0, y + 60.0]),
        color,
        "it is whole"
    );
    app.advance(0.2);
    app.lift();
    app.advance(FRAME);
    let back = frame(&app, "Options")[1] - place[1];
    assert!(back > 0.0 && back < down, "{back} after {down}");
    app.settle();
    assert_eq!(frame(&app, "Options"), place);

    let at = [x + 80.0, y];
    app.tap_at(200.0, 100.0);
    let gone = watch(&mut app, "Options", at);
    let away = pixel_at(&mut app, at);
    expect_a_fade(&gone, place, color, away);

    is_open.set(true);
    app.settle();
    app.press([x, y]);
    app.move_finger([x, y + 150.0], 0.1);
    let held = frame(&app, "Options")[1];
    app.lift();
    app.advance(FRAME);
    assert!(!is_open.get() && frame(&app, "Options")[1] > held, "out");
    app.settle();
    assert!(app.find("Options").is_none());
}

#[test]
fn a_sheet_that_is_caught_as_it_fades_is_there_at_once() {
    let is_open = signal(false);
    let content = || column().height(300.0).child(note("Options"));
    let mut app = calm(move || column().fill().child(sheet(is_open, content)));
    is_open.set(true);
    app.advance(0.05);
    let place = frame(&app, "Options");
    let [x, y] = middle(place);
    app.press([x, y]);
    app.move_finger([x, y + 30.0], 0.1);
    let down = frame(&app, "Options")[1] - place[1];
    assert!((10.0..=30.0).contains(&down), "{down}");
    app.lift();
    app.settle();
    assert_eq!((is_open.get(), frame(&app, "Options")), (true, place));
}

#[test]
fn a_sheet_that_was_open_before_the_user_asked_leaves_at_once() {
    let is_open = signal(true);
    let page = move || column().fill().child(sheet(is_open, || note("Options")));
    let mut app = open(USUAL, page);
    app.settle();
    app.set_reduced_motion(true);
    is_open.set(false);
    app.advance(FRAME);
    assert_eq!(app.find("Options").map(|found| found.frame), None);
    is_open.set(true);
    app.advance(FRAME);
    assert!(app.is_moving(), "the next one fades");
}

#[test]
fn a_sheet_goes_to_another_stop_at_once() {
    let stop = signal(0);
    let mut app = calm(move || {
        let sheet = sheet(signal(true), || note("Options"));
        column().fill().child(sheet.stops([0.3, 0.8]).at_stop(stop))
    });
    app.settle();
    let low = frame(&app, "Options")[1];
    stop.set(1);
    app.advance(FRAME);
    let high = frame(&app, "Options")[1];
    assert!(high < low - 300.0, "{high} from {low}");
    assert!(!app.is_moving());
}

#[test]
fn a_sheet_under_another_stays_where_it_is_until_it_is_behind_it() {
    let [first, second] = [signal(true), signal(false)];
    let mut app = calm(move || {
        let sheets = [(first, "First"), (second, "Second")].map(|(is_open, name)| {
            let content = move || column().child(note(name));
            sheet(is_open, content)
                .look(SheetLook::FLOATING)
                .stops([1.0])
        });
        column().fill().children(sheets.map(Element::from))
    });
    app.settle();
    let place = |app: &Headless| {
        let nodes = app.scene().order().iter().map(|layer| &app.scene()[*layer]);
        let scaled = nodes.filter(|layer| layer.placement().transform.scale() < 0.99);
        scaled.count()
    };
    assert_eq!(place(&app), 0);
    second.set(true);
    app.advance(0.1);
    assert_eq!(place(&app), 0, "the next one is not there yet");
    app.settle();
    assert!(place(&app) > 0, "it is behind it");
    second.set(false);
    app.advance(FRAME);
    assert_eq!(place(&app), 0, "it is there before it is seen again");
}

#[test]
fn what_is_pulled_goes_on_from_the_finger_and_leaves_at_once() {
    let is_loading = signal(false);
    let row_at = |index: Signal<usize>| text(move || format!("Row {}", index.get()));
    let mut app = calm(move || {
        let rows = refreshable(list(40, 40.0, row_at), is_loading, || {});
        column().padding_edges(safe_area).child(rows)
    });
    let top = |app: &Headless| app.find("Loading").map(|arc| arc.frame[1]);
    app.press([200.0, 100.0]);
    app.move_finger([200.0, 400.0], 0.3);
    let held = top(&app).expect("it follows the finger");
    app.lift();
    assert!(is_loading.get());
    app.advance(FRAME);
    let next = top(&app).expect("it is loading");
    app.settle();
    let rest = top(&app).expect("it is loading");
    assert!(next < held && next > rest, "{held}, {next}, {rest}");

    let arc = frame(&app, "Loading");
    let before = accented(&mut app, arc);
    app.advance(0.2);
    assert_ne!(accented(&mut app, arc), before, "it turns");
    is_loading.set(false);
    app.advance(FRAME);
    assert_eq!(top(&app), None);
}

#[test]
fn a_swiped_row_follows_the_finger_and_closes_at_once() {
    let mut app = calm(|| {
        let mail = swipeable(list_row("Tide")).trailing(swipe_action("Archive", || {}));
        column().padding_edges(safe_area).child(mail)
    });
    let end = |app: &Headless| {
        let [x, _, width, _] = frame(app, "Tide");
        x + width
    };
    let place = end(&app);
    app.press([300.0, 80.0]);
    app.move_finger([230.0, 80.0], 0.2);
    let held = end(&app);
    assert!(held < place - 30.0, "{held}");
    app.lift();
    app.advance(FRAME);
    let next = end(&app);
    assert!(next < held && next > place - 80.0, "{next} after {held}");
    app.settle();
    assert_eq!(end(&app), place - 80.0);
    app.tap_at(200.0, 500.0);
    app.advance(FRAME);
    assert_eq!(end(&app), place);
}

#[test]
fn controls_have_their_new_state_at_once() {
    let (is_on, is_checked, chosen) = (signal(false), signal(false), signal(0));
    let mut app = calm(move || {
        let controls = [
            Element::from(switch(is_on).label("Sound")),
            checkbox("Remember me", is_checked).into(),
            segmented(chosen, ["Day", "Week", "Month"]).into(),
        ];
        let page = column().padding_edges(|| safe_area() + Insets::all(20.0));
        page.gap(20.0).children(controls)
    });
    app.settle();
    let picture = |app: &mut Headless| app.picture();
    let before = picture(&mut app);
    is_on.set(true);
    is_checked.set(true);
    chosen.set(2);
    app.advance(FRAME);
    let at_once = picture(&mut app);
    assert!(!app.is_moving());
    app.advance(1.0);
    assert!(at_once != before && at_once == picture(&mut app));
}

#[test]
fn what_says_that_it_loads_turns() {
    let mut app = calm(|| column().padding(100.0).child(spinner()));
    let arc = frame(&app, "Loading");
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(accented(&mut app, arc));
        app.advance(0.1);
    }
    assert!(seen.windows(2).all(|pair| pair[0] != pair[1]));
}
