//! Controls for a user who asked for more contrast, measured on their pictures by the numbers of WCAG.

use aratu_components::{
    ButtonKind, body, button, calendar, caption, card, dialog, progress_bar, search_field,
    segmented, separator, sheet, slider, stepper, switch, text_field, theme, wheel,
};
use aratu_ui::{
    Appearance, Date, Element, Headless, Insets, Preferences, column, row, safe_area, signal,
};

use crate::ink::{contrast, frame, luminance, pixels};
use crate::phone::{USUAL, open};

const TEXT: f32 = 7.0;
const SHAPE: f32 = 3.0;

fn seen(root: impl FnOnce() -> Element + 'static) -> Headless {
    Headless::set_preferences(Preferences {
        more_contrast: true,
        ..Preferences::NONE
    });
    let app = open(USUAL, move || {
        let page = column().padding_edges(|| safe_area() + Insets::all(20.0));
        page.gap(16.0).child(root())
    });
    Headless::set_preferences(Preferences::NONE);
    app
}

fn in_both(app: &mut Headless, check: impl Fn(&mut Headless, Appearance)) {
    for appearance in [Appearance::Light, Appearance::Dark] {
        app.set_appearance(appearance);
        app.settle();
        check(app, appearance);
    }
}

// The contrast of the lightest and the darkest pixel of a strip over an edge.
fn most_apart(app: &mut Headless, strip: [f32; 4]) -> f32 {
    let lights: Vec<f32> = pixels(app, strip).into_iter().map(luminance).collect();
    let lightest = lights.iter().copied().fold(0.0, f32::max);
    let darkest = lights.iter().copied().fold(1.0, f32::min);
    (lightest + 0.05) / (darkest + 0.05)
}

// Over the edge at the left of what has this name, halfway down.
fn edge(app: &Headless, name: &str) -> [f32; 4] {
    let [x, y, _, height] = frame(app, name);
    [x - 4.0, y + height / 2.0, 6.0, 1.0]
}

#[test]
fn texts_are_read_on_every_ground() {
    let mut app = seen(|| {
        let inside = card().child(caption("On a card")).child(body("Words"));
        let answer = button("Delete").kind(ButtonKind::Danger);
        column()
            .gap(12.0)
            .child(caption("On the page"))
            .child(inside)
            .child(search_field(signal(String::new())).placeholder("Look for"))
            .child(text_field(signal(String::new())).placeholder("Your name"))
            .child(button("Save"))
            .child(button("Later").kind(ButtonKind::Secondary))
            .child(button("Skip").kind(ButtonKind::Plain))
            .child(answer)
    });
    let texts = [
        "On the page",
        "On a card",
        "Words",
        "Save",
        "Later",
        "Skip",
        "Delete",
        "Look for",
        "Your name",
    ];
    in_both(&mut app, |app, appearance| {
        for text in texts {
            let [x, y, width, height] = frame(app, text);
            let inside = [x + 16.0, y + 4.0, width - 32.0, height - 8.0];
            let measured = contrast(
                app,
                if width > 100.0 {
                    inside
                } else {
                    frame(app, text)
                },
            );
            assert!(measured >= TEXT, "{text} has {measured} in {appearance:?}");
        }
    });
}

#[test]
fn boxes_and_bars_have_edges_that_are_seen() {
    let mut app = seen(|| {
        let bar = |name| row().accessibility_label(name);
        column()
            .gap(12.0)
            .child(card().accessibility_label("Card"))
            .child(bar("Line").child(separator().grow(1.0)))
            .child(text_field(signal(String::new())).label("Name"))
            .child(search_field(signal(String::new())).placeholder("Find"))
            .child(button("Later").kind(ButtonKind::Secondary))
            .child(progress_bar(0.0))
            .child(slider(signal(0.0)).label("Volume"))
            .child(switch(signal(false)).label("Sound"))
    });
    in_both(&mut app, |app, appearance| {
        for name in ["Card", "Name", "Find", "Later", "Progress"] {
            let measured = {
                let strip = edge(app, name);
                most_apart(app, strip)
            };
            assert!(measured >= SHAPE, "{name} has {measured} in {appearance:?}");
        }
        for name in ["Volume", "Sound"] {
            let [x, y, width, height] = frame(app, name);
            let end = if name == "Volume" {
                390.0 - 20.0
            } else {
                x + width.min(52.0)
            };
            let strip = [end - 5.0, y + height / 2.0, 9.0, 1.0];
            let measured = most_apart(app, strip);
            assert!(measured >= SHAPE, "{name} has {measured} in {appearance:?}");
        }
        let [x, y, ..] = frame(app, "Line");
        let line = most_apart(app, [x + 40.0, y - 3.0, 1.0, 7.0]);
        assert!(line >= SHAPE, "a line has {line} in {appearance:?}");
    });
}

#[test]
fn what_is_over_the_app_has_an_edge_that_is_seen() {
    let is_open = [signal(false), signal(false)];
    let mut app = seen(move || {
        let content = || body("Filters").accessibility_label("Filters");
        column()
            .child(dialog(is_open[0], "Delete it?").action("Keep", ButtonKind::Secondary, || {}))
            .child(sheet(is_open[1], content))
    });
    let names = ["Delete it?", "Filters"];
    in_both(&mut app, |app, appearance| {
        for (is_open, name) in is_open.into_iter().zip(names) {
            is_open.set(true);
            app.settle();
            let [x, y, width, _] = frame(app, name);
            let over_the_top = [x + width / 2.0, y - 60.0, 1.0, 58.0];
            let lights = pixels(app, over_the_top).into_iter().map(luminance);
            let lights: Vec<f32> = lights.collect();
            let steps = lights.windows(2).map(|pair| {
                let [one, other] = [pair[0], pair[1]].map(|light| light + 0.05);
                one.max(other) / one.min(other)
            });
            let edge = steps.fold(1.0, f32::max);
            assert!(edge >= SHAPE, "{name} has {edge} in {appearance:?}");
            is_open.set(false);
            app.settle();
        }
    });
}

#[test]
fn what_is_chosen_or_filled_is_told_from_the_rest() {
    let mut app = seen(|| {
        column()
            .gap(12.0)
            .child(segmented(signal(1), ["Day", "Week", "Month"]))
            .child(progress_bar(0.5))
            .child(stepper(signal(2)).label("Guests"))
            .child(wheel(signal(3), 9, |hour| format!("{hour} h")).label("Hour"))
    });
    in_both(&mut app, |app, appearance| {
        let strip = edge(app, "Week");
        let chosen = most_apart(app, strip);
        assert!(chosen >= SHAPE, "a segment has {chosen} in {appearance:?}");
        let [x, y, width, _] = frame(app, "Progress");
        let filled = most_apart(app, [x + width / 2.0 - 6.0, y + 2.0, 12.0, 0.4]);
        assert!(filled >= SHAPE, "a bar has {filled} in {appearance:?}");
        let [_, y, _, height] = frame(app, "Hour");
        let band = most_apart(app, [16.0, y + height / 2.0, 8.0, 1.0]);
        assert!(band >= SHAPE, "a wheel has {band} in {appearance:?}");
    });
}

#[test]
fn a_wheel_is_read_to_its_ends() {
    let mut app = seen(|| {
        let hours = wheel(signal(3), 9, |hour| format!("{hour} h"));
        column().child(hours.label("Hour"))
    });
    in_both(&mut app, |app, appearance| {
        let [x, y, width, height] = frame(app, "Hour");
        let middle = x + width / 2.0;
        for row in [-2.0, -1.0, 0.0, 1.0, 2.0] {
            let top = y + height / 2.0 + (row - 0.5) * 38.0;
            let measured = contrast(app, [middle - 20.0, top + 4.0, 40.0, 30.0]);
            assert!(measured >= TEXT, "{row} has {measured} in {appearance:?}");
        }
    });
}

#[test]
fn what_cannot_be_chosen_is_pale_and_seen() {
    let mut app = open(USUAL, || {
        let day = |day| Date::new(2026, 1, day).expect("a day");
        let days = calendar(signal(Some(day(15)))).range(day(10)..=day(20));
        column()
            .padding_edges(|| safe_area() + Insets::all(20.0))
            .child(days)
            .child(stepper(signal(0)).label("Guests"))
    });
    let names = [
        "Friday, January 9, 2026",
        "Wednesday, January 21, 2026",
        "Previous month",
        "Decrease",
    ];
    in_both(&mut app, |app, appearance| {
        for name in names {
            let part = frame(app, name);
            app.set_more_contrast(false);
            let before = contrast(app, part);
            app.set_more_contrast(true);
            let measured = contrast(app, part);
            assert!(before < SHAPE, "{name} had {before} in {appearance:?}");
            assert!(measured >= SHAPE, "{name} has {measured} in {appearance:?}");
        }
        let can_be = frame(app, "Friday, January 16, 2026");
        let (can_be, cannot) = (contrast(app, can_be), frame(app, names[0]));
        let cannot = contrast(app, cannot);
        assert!(can_be > 1.5 * cannot, "{can_be} beside {cannot}");
    });
}

#[test]
fn colors_follow_while_an_app_runs() {
    let mut app = open(USUAL, || {
        let page = column().padding_edges(safe_area);
        page.child(caption("Muted"))
            .child(card().accessibility_label("Card"))
    });
    let measure = |app: &mut Headless| {
        let (words, line) = (frame(app, "Muted"), edge(app, "Card"));
        [contrast(app, words), most_apart(app, line)]
    };
    let before = measure(&mut app);
    let usual = theme::colors();
    app.set_more_contrast(true);
    let [words, line] = measure(&mut app);
    assert!(before[0] < TEXT && words >= TEXT, "{before:?} to {words}");
    assert!(before[1] < SHAPE && line >= SHAPE, "{before:?} to {line}");
    let strong = theme::colors();
    assert_ne!(strong, usual);
    app.set_more_contrast(false);
    assert_eq!((theme::colors(), measure(&mut app)), (usual, before));
}
