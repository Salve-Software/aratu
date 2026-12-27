//! What a control does while it is disabled: nothing, and it says so.

use aratu_components::{
    button, checkbox, list_row, radio_group, segmented, slider, switch, text_field, theme,
};
use aratu_ui::{
    Appearance, Element, Headless, Key, Modifiers, Role, Signal, column, row, safe_area, scroll,
    signal, text,
};

use crate::Done;
use crate::ink::{contrast, frame, middle, pixel_at};
use crate::phone::{USUAL, open};

fn page(children: Vec<Element>) -> Element {
    column().padding_edges(safe_area).children(children)
}

fn is_disabled(app: &Headless, label: &str) -> bool {
    app.find(label).expect("the control").state.disabled
}

#[derive(Clone, Copy)]
struct Settings {
    is_off: Signal<bool>,
    wifi: Signal<bool>,
    accepts: Signal<bool>,
    size: Signal<usize>,
    range: Signal<usize>,
    volume: Signal<f32>,
}

impl Settings {
    fn new() -> Self {
        Self {
            is_off: signal(true),
            wifi: signal(false),
            accepts: signal(false),
            size: signal(0),
            range: signal(0),
            volume: signal(0.5),
        }
    }

    fn open(self) -> Headless {
        open(USUAL, move || {
            let off = self.is_off;
            page(vec![
                row()
                    .child(switch(self.wifi).label("Wi-Fi").disabled(off))
                    .shrink(0.0),
                checkbox("I accept", self.accepts).disabled(off).into(),
                radio_group(self.size, ["Small", "Large"])
                    .disabled(off)
                    .into(),
                segmented(self.range, ["Day", "Week"]).disabled(off).into(),
                slider(self.volume).label("Volume").disabled(off).into(),
            ])
        })
    }

    fn chosen(self) -> (bool, bool, usize, usize, f32) {
        let marks = (self.wifi.get(), self.accepts.get());
        let (size, range) = (self.size.get(), self.range.get());
        (marks.0, marks.1, size, range, self.volume.get())
    }
}

const CONTROLS: [&str; 5] = ["Wi-Fi", "I accept", "Large", "Week", "Volume"];

#[test]
fn a_disabled_control_keeps_its_value_whatever_a_finger_does() {
    let settings = Settings::new();
    let mut app = settings.open();
    for label in CONTROLS {
        assert!(is_disabled(&app, label), "{label}");
        let [x, y, width, height] = frame(&app, label);
        app.tap_at(x + width * 0.9, y + height / 2.0);
        app.drag(
            [x + 10.0, y + height / 2.0],
            [x + width - 10.0, y + height / 2.0],
            0.2,
        );
    }
    app.settle();
    assert_eq!(settings.chosen(), (false, false, 0, 0, 0.5));

    settings.is_off.set(false);
    app.settle();
    for label in &CONTROLS[..4] {
        assert!(!is_disabled(&app, label), "{label}");
        app.tap(label);
    }
    let [x, y, width, height] = frame(&app, "Volume");
    app.tap_at(x + width - 13.0, y + height / 2.0);
    app.settle();
    assert_eq!(settings.chosen(), (true, true, 1, 1, 1.0));
}

#[test]
fn a_switch_that_is_disabled_under_a_finger_goes_back() {
    let (is_on, is_off) = (signal(false), signal(false));
    let mut app = open(USUAL, move || {
        let wifi = switch(is_on).label("Wi-Fi").disabled(is_off);
        page(vec![row().child(wifi)])
    });
    let place = middle(frame(&app, "Wi-Fi"));
    let at_rest = pixel_at(&mut app, place);
    app.press([place[0] - 16.0, place[1]]);
    app.move_finger([place[0] + 10.0, place[1]], 0.1);
    is_off.set(true);
    app.move_finger([place[0] + 16.0, place[1]], 0.1);
    app.lift();
    is_off.set(false);
    app.settle();
    assert_eq!((is_on.get(), pixel_at(&mut app, place)), (false, at_rest));
}

#[test]
fn a_disabled_row_takes_no_taps_and_neither_does_what_is_in_it() {
    let (done, is_off, is_on) = (Done::new(), signal(true), signal(false));
    let mut app = open(USUAL, move || {
        let set_up = button("Set up").small().on_tap(done.tell("set up"));
        let backup = list_row("Backup").trailing(set_up).disabled(is_off);
        page(vec![
            backup.on_tap(done.tell("backup")).into(),
            list_row("Wi-Fi").switch(is_on).disabled(is_off).into(),
        ])
    });
    for label in ["Backup", "Set up", "Wi-Fi"] {
        assert!(is_disabled(&app, label), "{label}");
        app.tap(label);
    }
    app.settle();
    assert_eq!((done.get(), is_on.get()), (vec![], false));

    is_off.set(false);
    app.settle();
    for label in ["Backup", "Set up", "Wi-Fi"] {
        app.tap(label);
    }
    app.settle();
    assert_eq!((done.get(), is_on.get()), (vec!["backup", "set up"], true));
}

#[test]
fn a_disabled_row_does_not_light_up_and_still_scrolls() {
    let mut app = open(USUAL, || {
        let rows = (0..40).map(|at| {
            let row = list_row(format!("Row {at}")).on_tap(|| {});
            Element::from(row.disabled(true))
        });
        page(vec![scroll().flex(1.0).children(rows)])
    });
    let place = [380.0, 420.0];
    let before = pixel_at(&mut app, place);
    app.press(place);
    app.advance(0.3);
    assert_eq!(pixel_at(&mut app, place), before);
    app.move_finger([380.0, 120.0], 0.2);
    app.lift();
    app.settle();
    assert!(app.find("Row 0").is_none());
}

#[test]
fn a_disabled_field_is_read_and_not_written_in() {
    let (name, email, city) = (
        signal("Ana".to_owned()),
        signal("ana@example.com".to_owned()),
        signal(String::new()),
    );
    let is_off = signal(true);
    let mut app = open(USUAL, move || {
        let gap = column().gap(16.0);
        page(vec![
            gap.child(text_field(name).label("Name"))
                .child(text_field(email).label("Email").disabled(is_off))
                .child(text_field(city).label("City")),
        ])
    });
    let found = app.find("Email").expect("the field");
    assert_eq!(
        (found.role, &*found.value, found.state.disabled),
        (Role::TextField, "ana@example.com", true)
    );
    app.tap("Email");
    assert!(!app.is_keyboard_shown());
    app.type_text("!");
    app.hold("Email");
    assert_eq!((&*email.get(), app.selected()), ("ana@example.com", None));

    app.tap("Name");
    app.press_key(Key::Enter, Modifiers::default());
    app.type_text("Belém");
    assert_eq!(&*city.get(), "Belém", "the return key passes over it");
}

#[test]
fn a_field_that_gets_disabled_puts_the_keyboard_away() {
    let (name, is_sending, is_focused) = (signal(String::new()), signal(false), signal(false));
    let mut app = open(USUAL, move || {
        let field = text_field(name).label("Name").focused(is_focused);
        page(vec![field.disabled(is_sending).into()])
    });
    app.tap("Name");
    app.type_text("Ana");
    assert!(app.is_keyboard_shown());
    is_sending.set(true);
    app.settle();
    assert_eq!((app.is_keyboard_shown(), is_focused.get()), (false, false));
    is_focused.set(true);
    app.settle();
    assert_eq!((app.is_keyboard_shown(), is_focused.get()), (false, false));
}

#[test]
fn a_disabled_control_fades_as_it_changes() {
    let is_off = signal(false);
    let mut app = open(USUAL, move || {
        let accepts = checkbox("I accept", signal(true)).disabled(is_off);
        page(vec![accepts.into(), text("Below")])
    });
    let darkest = |app: &mut Headless| {
        let [_, y, _, height] = frame(app, "I accept");
        let mark = pixel_at(app, [4.0, y + height / 2.0]);
        mark[0]
    };
    let usual = darkest(&mut app);
    assert_eq!(usual, theme::accent().0[0]);
    is_off.set(true);
    let mut seen = vec![usual];
    for _ in 0..30 {
        app.advance(1.0 / 120.0);
        seen.push(darkest(&mut app));
    }
    assert!(seen.is_sorted() && seen[30] > usual + 60, "{seen:?}");
    assert!(
        seen.windows(2).all(|pair| pair[1] - pair[0] < 40),
        "{seen:?}"
    );
}

#[test]
fn a_disabled_box_is_as_faded_at_its_edge_as_inside() {
    let mut app = open(USUAL, || {
        let accepts = checkbox("I accept", signal(true)).disabled(true);
        page(vec![accepts.into()])
    });
    let [_, y, _, height] = frame(&app, "I accept");
    let [edge, inside] = [0.7, 4.0].map(|x| pixel_at(&mut app, [x, y + height / 2.0]));
    let apart = edge
        .iter()
        .zip(inside)
        .map(|(one, other)| one.abs_diff(other));
    assert!(apart.max() <= Some(2), "{edge:?} beside {inside:?}");
}

#[test]
fn the_words_of_a_disabled_control_can_still_be_read() {
    let mut app = open(USUAL, || {
        let email = signal("ana@example.com".to_owned());
        page(vec![
            radio_group(signal(0), ["Small"]).disabled(true).into(),
            list_row("Backup").disabled(true).on_tap(|| {}).into(),
            segmented(signal(1), ["Day", "Week"]).disabled(true).into(),
            text_field(email).label("Email").disabled(true).into(),
        ])
    });
    for appearance in [Appearance::Light, Appearance::Dark] {
        app.set_appearance(appearance);
        for label in ["Small", "Backup", "Day", "Week", "Email"] {
            let [x, y, width, height] = frame(&app, label);
            let words = [x + 40.0, y + 8.0, width - 50.0, height - 16.0];
            let words = if label == "Backup" {
                [x, y, width, height]
            } else {
                words
            };
            let contrast = contrast(&mut app, words);
            assert!(contrast >= 4.5, "{label}: {contrast} in {appearance:?}");
        }
    }
}
