//! The color behind what is selected.

use aratu_scene::Rgba;

use crate::{Element, Headless, Selection, Signal, signal, text, text_area, text_input};

const WORDS: &str = "Low tide";
const TINT: Rgba = Rgba::rgb(0, 90, 200);
const CLEAR_TINT: Rgba = Rgba::new(0, 90, 200, 64);
const YELLOW: Rgba = Rgba::new(255, 220, 0, 128);
const PINK: Rgba = Rgba::rgb(255, 180, 200);

fn selected() -> Signal<Selection> {
    signal(Selection {
        anchor: 0,
        caret: 3,
        composing: None,
    })
}

fn fields() -> [(&'static str, Element); 3] {
    let words = || signal(String::from(WORDS));
    [
        ("a field", text_input(words())),
        ("an area", text_area(words())),
        ("a text", text(WORDS).selectable()),
    ]
}

fn show(field: Element) -> Headless {
    let field = field.tint(TINT).focused(signal(true));
    let field = field.selection(selected());
    let mut app = Headless::new(200.0, 100.0, 1.0, move || field);
    app.settle();
    app
}

fn widths(app: &Headless, color: Rgba) -> Vec<f32> {
    let scene = app.scene();
    let layers = scene.order().iter().map(|layer| &scene[*layer].quads);
    let quads = layers.flat_map(|quads| quads.rects().iter().zip(quads.styles()));
    quads
        .filter(|(rect, style)| rect.w > 0.0 && style.fill == color)
        .map(|(rect, _)| rect.w)
        .collect()
}

#[test]
fn what_is_selected_has_the_tint_if_the_app_sets_no_other_color() {
    for (name, field) in fields() {
        let app = show(field);
        assert_eq!(widths(&app, CLEAR_TINT).len(), 1, "{name}");
    }
}

#[test]
fn what_is_selected_has_the_color_that_the_app_sets() {
    for (name, field) in fields() {
        let app = show(field.selection_color(YELLOW));
        assert_eq!(widths(&app, YELLOW).len(), 1, "{name}");
        assert_eq!(widths(&app, CLEAR_TINT).len(), 0, "{name}");
    }
}

#[test]
fn a_text_may_have_the_color_before_it_can_be_selected() {
    let app = show(text(WORDS).selection_color(YELLOW).selectable());
    assert_eq!(widths(&app, YELLOW).len(), 1);
}

#[test]
fn the_color_of_a_selection_follows_a_signal() {
    for (name, field) in fields() {
        let color = signal(YELLOW);
        let mut app = show(field.selection_color(color));
        let before = widths(&app, YELLOW);
        color.set(PINK);
        app.settle();
        assert_eq!(widths(&app, PINK), before, "{name}");
        assert_eq!(widths(&app, YELLOW).len(), 0, "{name}");
    }
}

#[test]
fn the_caret_keeps_the_tint() {
    let words = signal(String::from(WORDS));
    let end = signal(Selection {
        anchor: WORDS.len(),
        caret: WORDS.len(),
        composing: None,
    });
    let field = move || {
        let field = text_input(words).focused(signal(true)).selection(end);
        field.tint(TINT).selection_color(YELLOW)
    };
    let mut app = Headless::new(200.0, 100.0, 1.0, field);
    app.settle();
    assert_eq!(widths(&app, TINT).len(), 1);
    assert_eq!(widths(&app, YELLOW).len(), 0);
}
