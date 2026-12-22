use aratu_scene::Scene;

use super::{BLUE, GREEN, RED, quad_at};
use crate::{
    Element, Headless, Rgba, Signal, column, context, overlay, provide, row, scroll, show, signal,
    text,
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
