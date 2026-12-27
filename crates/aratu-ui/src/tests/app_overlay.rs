use aratu_scene::Scene;

use super::shared_elements::boxes;
use super::{BLUE, GREEN, RED, quad_at};
use crate::{
    Element, Headless, Rgba, Signal, Transition, column, context, overlay, provide, row, scroll,
    show, signal, text,
};

const SIZE: (f32, f32) = (400.0, 800.0);

fn app_with(root: impl FnOnce() -> Element + 'static) -> Headless {
    Headless::new(SIZE.0, SIZE.1, 1.0, root)
}

fn cover(color: Rgba) -> Element {
    column().absolute().inset(0.0).background(color)
}

fn fill_at(scene: &Scene, x: f32, y: f32) -> Rgba {
    quad_at(scene, x, y).1.fill
}

#[test]
fn an_overlay_covers_the_window_from_inside_a_scroll() {
    let is_open = signal(false);
    let mut app = app_with(move || {
        let owner = row()
            .size(50.0, 50.0)
            .child(overlay(move || is_open.get(), || cover(BLUE)));
        let floating = row().absolute().bottom(0.0).size(80.0, 80.0);
        column()
            .size(200.0, 200.0)
            .background(RED)
            .child(scroll().size(100.0, 100.0).child(owner))
            .child(floating.background(GREEN))
    });
    assert_eq!(fill_at(app.scene(), 150.0, 50.0), RED);
    assert_eq!(fill_at(app.scene(), 10.0, 190.0), GREEN);

    is_open.set(true);
    app.settle();
    for (x, y) in [(1.0, 1.0), (10.0, 190.0), (399.0, 799.0)] {
        assert_eq!(fill_at(app.scene(), x, y), BLUE, "{x}, {y}");
    }
    is_open.set(false);
    app.settle();
    assert_eq!(fill_at(app.scene(), 150.0, 50.0), RED);
}

#[test]
fn what_is_mounted_later_goes_under_the_overlay() {
    let is_later = signal(false);
    let mut app = app_with(move || {
        let later = || row().absolute().size(60.0, 60.0).background(GREEN);
        column()
            .fill()
            .child(overlay(|| true, || cover(BLUE)))
            .child(show(move || is_later.get(), later))
    });
    is_later.set(true);
    app.settle();
    assert_eq!(fill_at(app.scene(), 10.0, 10.0), BLUE);
}

#[test]
fn an_overlay_covers_the_absolute_elements_it_comes_from() {
    let is_open = signal(false);
    let mut app = app_with(move || {
        let card = || row().size(400.0, 200.0).shrink(0.0).background(RED);
        let page = scroll()
            .fill()
            .child(card())
            .child(overlay(move || is_open.get(), || cover(BLUE)))
            .child(card().opacity(0.9));
        let later = row().absolute().bottom(0.0).size(400.0, 60.0);
        column()
            .fill()
            .child(column().absolute().inset(0.0).child(page))
            .child(later.background(GREEN))
    });
    is_open.set(true);
    app.settle();
    for y in [10.0, 300.0, 790.0] {
        assert_eq!(fill_at(app.scene(), 10.0, y), BLUE, "at {y}");
    }
}

#[test]
fn an_overlay_is_removed_with_the_element_that_has_it() {
    let has_screen = signal(true);
    let mut app = app_with(move || {
        let screen = || column().child(overlay(|| true, || text("Dialog")));
        column()
            .fill()
            .child(text("App"))
            .child(show(move || has_screen.get(), screen))
    });
    assert_eq!(app.read(), ["App", "Dialog"]);
    has_screen.set(false);
    app.settle();
    assert_eq!(app.read(), ["App"]);
}

#[test]
fn what_leaves_an_overlay_goes_with_the_element_that_has_it() {
    let (is_there, is_open) = (signal(true), signal(true));
    let note = || cover(BLUE).transition(Transition::fade());
    let page = move || column().fill().child(overlay(is_open, note));
    let mut app = app_with(move || column().fill().child(show(is_there, page)));
    app.settle();
    is_open.set(false);
    app.advance(0.05);
    assert_eq!(boxes(app.scene(), BLUE).len(), 1, "it fades");
    is_there.set(false);
    app.settle();
    assert!(boxes(app.scene(), BLUE).is_empty());
}

#[test]
fn only_a_modal_is_read_while_it_is_open() {
    let is_open = signal(false);
    let mut app = app_with(move || {
        let dialog = || cover(BLUE).accessibility_modal().child(text("Delete?"));
        column()
            .fill()
            .child(text("Under it"))
            .child(overlay(|| true, || text("A message")))
            .child(overlay(move || is_open.get(), dialog))
    });
    assert_eq!(app.read(), ["Under it", "A message"]);
    is_open.set(true);
    app.settle();
    assert_eq!(app.read(), ["Delete?"]);
}

#[test]
fn an_overlay_gets_the_context_of_its_place() {
    #[derive(Clone, Copy)]
    struct Name(&'static str);
    let is_open = signal(false);
    let screen = move || {
        provide(Name("Ana"));
        let greeting = || text(context::<Name>().map_or("nobody", |name| name.0));
        column().child(overlay(move || is_open.get(), greeting))
    };
    let mut app = app_with(move || column().fill().child(show(|| true, screen)));
    is_open.set(true);
    app.settle();
    assert_eq!(app.read(), ["Ana"]);
}

#[test]
fn a_field_and_a_button_work_inside_an_overlay() {
    let (name, taps): (Signal<String>, Signal<u32>) = (signal(String::new()), signal(0));
    let mut app = app_with(move || {
        let form = move || {
            let field = crate::text_input(name).placeholder("Name").padding(8.0);
            let save = row()
                .padding(8.0)
                .on_tap(move || taps.update(|taps| *taps += 1))
                .child(text("Save"));
            cover(BLUE).child(field).child(save)
        };
        column().fill().child(overlay(|| true, form))
    });
    app.tap("Name");
    app.type_text("Caio");
    app.tap("Save");
    assert_eq!((name.get(), taps.get()), ("Caio".into(), 1));
}

#[test]
fn the_overlay_that_opens_last_is_over_the_others() {
    let [is_first_open, is_second_open] = [signal(false), signal(false)];
    let taps = signal(Vec::new());
    let mut app = app_with(move || {
        let dialog = move |name: &'static str, color| {
            let button = row().size(100.0, 100.0).accessibility_label(name);
            let button = button.on_tap(move || taps.update(|taps| taps.push(name)));
            cover(color).accessibility_modal().child(button)
        };
        let first = overlay(move || is_first_open.get(), move || dialog("First", RED));
        let second = overlay(move || is_second_open.get(), move || dialog("Second", BLUE));
        column().fill().child(first).child(second)
    });
    let mut open = |which: Signal<bool>| {
        which.set(true);
        app.settle();
        app.tap_at(50.0, 50.0);
        (app.read(), fill_at(app.scene(), 200.0, 200.0))
    };
    assert_eq!(open(is_second_open), (vec!["Second".into()], BLUE));
    assert_eq!(open(is_first_open), (vec!["First".into()], RED));
    is_second_open.set(false);
    assert_eq!(open(is_first_open), (vec!["First".into()], RED));
    assert_eq!(open(is_second_open), (vec!["Second".into()], BLUE));
    assert_eq!(taps.get(), ["Second", "First", "First", "Second"]);
}

#[test]
fn the_box_of_an_overlay_goes_over_the_others_with_it() {
    let [is_first_open, is_second_open] = [signal(false), signal(false)];
    let mut app = app_with(move || {
        let mark = || row().absolute().size(20.0, 20.0).background(GREEN);
        let first = overlay(move || is_first_open.get(), mark).background(RED);
        let second = overlay(move || is_second_open.get(), mark).background(BLUE);
        column().fill().child(first).child(second)
    });
    for (which, color) in [(is_second_open, BLUE), (is_first_open, RED)] {
        which.set(true);
        app.settle();
        let shown = [10.0, 200.0].map(|at| fill_at(app.scene(), at, at));
        assert_eq!(shown, [GREEN, color]);
    }
}

#[test]
fn an_overlay_given_as_an_item_or_shown_alone_is_over_the_app() {
    let places: [fn() -> Element; 3] = [
        || column().each_value(|| vec![1], |_| sheet()),
        || column().child(show(true, sheet)),
        || column().child(sheet()),
    ];
    fn sheet() -> Element {
        overlay(true, || column().fill().child(text("Over the app")))
    }
    for place in places {
        let app = Headless::new(300.0, 600.0, 1.0, move || {
            let above = row().height(200.0).shrink(0.0);
            column().padding(40.0).child(above).child(place())
        });
        let [x, y, ..] = app.find("Over the app").expect("the sheet").frame;
        assert_eq!([x, y], [0.0, 0.0]);
    }
}

#[test]
fn a_row_that_comes_in_the_place_of_an_overlay_is_in_the_list() {
    let shown = signal(vec!["Sheet"]);
    let mut app = app_with(move || {
        let item = |name: &'static str| match name {
            "Sheet" => overlay(true, move || text(name)),
            _ => text(name).height(20.0),
        };
        let list = column().each_value(move || shown.get(), item);
        column().child(list).child(text("Below"))
    });
    let top = |app: &Headless, name: &str| app.find(name).expect("the text").frame[1];
    for now in [vec!["one"], vec!["two", "one"], vec!["Sheet", "two"]] {
        shown.set(now.clone());
        app.settle();
        let rows = now.iter().filter(|name| **name != "Sheet");
        let tops: Vec<f32> = rows.map(|name| top(&app, name)).collect();
        let expected = [0.0, 20.0, 40.0];
        assert_eq!(tops, expected[..tops.len()]);
        assert_eq!(top(&app, "Below"), expected[tops.len()]);
    }
}

#[test]
fn overlays_that_are_items_come_and_go() {
    let shown = signal(vec!["Ana", "Bia"]);
    let mut app = app_with(move || {
        let sheet = |name: &'static str| overlay(true, move || text(name));
        let list = column().each_value(move || shown.get(), sheet);
        column().child(list).child(text("Below"))
    });
    let order: [&[&str]; 5] = [&["Bia"], &[], &["Caio", "Ana"], &["Ana", "Caio"], &[]];
    for now in order {
        shown.set(now.to_vec());
        app.settle();
        let mut read = app.read();
        read.retain(|read| read != "Below");
        read.sort();
        let mut expected = now.to_vec();
        expected.sort_unstable();
        assert_eq!(read, expected);
        assert_eq!(app.find("Below").expect("the text").frame[1], 0.0);
    }
}
