mod area;
mod capitals;
mod corrections;
mod filled_in;
mod focus;
mod hint;
mod input_method;
mod next;
mod over_keyboard;
mod pads;
mod secure;
mod selection;
mod selection_color;
mod steps;
mod width;

use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{Key, Modifiers};

use super::in_window;
use crate::host::wishes::wishes;
use crate::host::{flush, testing, text_input};
use crate::{Element, Signal, column, mount, signal, text_area, text_input};

const INK: Rgba = Rgba::rgb(20, 20, 20);

fn field(value: Signal<String>) -> Element {
    column().fill().padding(20.0).child(
        text_input(value)
            .placeholder("Search")
            .font_size(16.0)
            .line_height(20.0)
            .color(INK)
            .padding(8.0)
            .width(200.0)
            .background(Rgba::WHITE),
    )
}

fn glyphs(scene: &Scene) -> Vec<(Rect, Rgba)> {
    let mut shown = Vec::new();
    for layer in scene.order() {
        let layer = &scene[*layer];
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            if rect.w > 0.0 {
                shown.push((in_window(layer, *rect), style.color));
            }
        }
    }
    shown.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    shown
}

fn drawn(scene: &Scene, alpha: u8) -> Vec<Rect> {
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let text = layers.filter(|layer| !layer.glyphs.is_empty());
    let quads = text.flat_map(|layer| {
        let quads = layer.quads.rects().iter().zip(layer.quads.styles());
        quads.map(|(rect, style)| (in_window(layer, *rect), style))
    });
    let Rgba([red, green, blue, _]) = INK;
    let mut drawn: Vec<Rect> = quads
        .filter(|(rect, style)| rect.w > 0.0 && style.fill == Rgba::new(red, green, blue, alpha))
        .map(|(rect, _)| rect)
        .collect();
    drawn.sort_by(|a, b| a.y.total_cmp(&b.y));
    drawn
}

fn marks(scene: &Scene) -> (Rect, Rect) {
    let caret = drawn(scene, 255).into_iter().find(|rect| rect.h > 1.0);
    let selection = drawn(scene, 64).first().copied();
    (caret.unwrap_or_default(), selection.unwrap_or_default())
}

fn press(scene: &mut Scene, x: f32, y: f32) {
    testing::press(scene, x, y);
    flush::flush(scene, 400.0, 200.0, 1.0);
}

fn typed(scene: &mut Scene, text: &str) {
    text_input::type_text(text);
    flush::flush(scene, 400.0, 200.0, 1.0);
}

fn pressed(scene: &mut Scene, key: Key) {
    text_input::key(key, Modifiers::default());
    flush::flush(scene, 400.0, 200.0, 1.0);
}

const COMMAND: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    command: false,
};

fn area(value: Signal<String>) -> Element {
    text_area(value)
        .font_size(16.0)
        .line_height(20.0)
        .color(INK)
        .padding(8.0)
        .width(120.0)
        .background(Rgba::WHITE)
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 400.0, 200.0, 1.0);
    scene
}

fn with(scene: &mut Scene, key: Key, modifiers: Modifiers) {
    text_input::key(key, modifiers);
    flush::flush(scene, 400.0, 200.0, 1.0);
}

fn cursor() -> usize {
    text_input::text_input()
        .expect("a focused field")
        .state
        .cursor
}

fn boxed(scene: &Scene) -> Rect {
    let quads = scene.order().iter().map(|layer| &scene[*layer].quads);
    let quads = quads.flat_map(|store| store.rects().iter().zip(store.styles()));
    let mut white = quads.filter(|(_, style)| style.fill == Rgba::WHITE);
    *white.next().expect("the field's background").0
}

#[test]
fn typing_into_a_focused_field_writes_its_value() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);

    press(&mut scene, 100.0, 35.0);
    typed(&mut scene, "crab");

    assert_eq!(value.get(), "crab");
    let shown = glyphs(&scene);
    assert_eq!(shown.len(), 4);
    assert!(shown.iter().all(|(_, color)| *color == INK));
    assert!(shown[0].0.x >= 28.0, "inside the padding: {:?}", shown[0].0);
}

#[test]
fn a_field_shows_its_placeholder_faintly_while_empty() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);

    let shown = glyphs(&scene);

    assert_eq!(shown.len(), 6, "Search");
    assert!(
        shown
            .iter()
            .all(|(_, color)| color.0[3] < 255 && color.0[3] > 0)
    );
    assert_eq!(value.get(), "", "the placeholder is not the value");
}

#[test]
fn a_placeholder_may_have_a_color_of_its_own() {
    let (gray, blue) = (Rgba::new(60, 60, 67, 76), Rgba::rgb(0, 0, 255));
    let (value, color) = (signal(String::new()), signal(gray));
    let is_all = |scene: &Scene, wanted: Rgba| {
        let shown = glyphs(scene);
        !shown.is_empty() && shown.iter().all(|(_, color)| *color == wanted)
    };
    let mut scene = Scene::new();
    let input = text_input(value).placeholder("Search").color(INK);
    let input = input.placeholder_color(color).size(200.0, 20.0);
    mount(&mut scene, input, 400.0, 200.0, 1.0);
    assert!(is_all(&scene, gray));

    color.set(blue);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert!(is_all(&scene, blue));

    value.set(String::from("crab"));
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert!(is_all(&scene, INK), "the text has its own color");
}

#[test]
fn keys_edit_at_the_cursor() {
    let mut scene = Scene::new();
    let value = signal(String::from("hello"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    pressed(&mut scene, Key::Backspace);
    pressed(&mut scene, Key::Left);
    pressed(&mut scene, Key::Left);
    typed(&mut scene, "X");

    assert_eq!(value.get(), "heXll");
    pressed(&mut scene, Key::End);
    typed(&mut scene, "!");
    assert_eq!(value.get(), "heXll!");
}

#[test]
fn a_press_puts_the_cursor_between_the_glyphs_under_it() {
    let mut scene = Scene::new();
    let value = signal(String::from("abcdef"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    let shown = glyphs(&scene);
    let between = (shown[2].0.x + shown[2].0.w + shown[3].0.x) / 2.0;

    press(&mut scene, between, 35.0);
    typed(&mut scene, "-");

    assert_eq!(value.get(), "abc-def");
}

#[test]
fn a_value_set_from_outside_shows_and_puts_the_cursor_at_its_end() {
    let mut scene = Scene::new();
    let value = signal(String::from("old"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 30.0, 35.0);

    value.set(String::from("new"));
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    typed(&mut scene, "s");

    assert_eq!(value.get(), "news");
    assert_eq!(glyphs(&scene).len(), 4);
}

#[test]
fn enter_calls_on_submit_with_the_text() {
    let mut scene = Scene::new();
    let value = signal(String::from("query"));
    let sent = Rc::new(RefCell::new(Vec::new()));
    let root =
        column()
            .fill()
            .padding(20.0)
            .child(text_input(value).padding(8.0).width(200.0).on_submit({
                let sent = Rc::clone(&sent);
                move |text| sent.borrow_mut().push(text.to_owned())
            }));
    mount(&mut scene, root, 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);

    pressed(&mut scene, Key::Enter);

    assert_eq!(*sent.borrow(), ["query"]);
}

#[test]
fn a_press_elsewhere_takes_the_focus_away() {
    let mut scene = Scene::new();
    let value = signal(String::new());
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 100.0, 35.0);

    press(&mut scene, 380.0, 180.0);
    typed(&mut scene, "lost");

    assert_eq!(value.get(), "");
    assert_eq!(marks(&scene).0, Rect::default(), "no caret");
}

#[test]
fn the_caret_stands_after_the_text_and_blinks() {
    let mut scene = Scene::new();
    let value = signal(String::from("ab"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    let (caret, _) = marks(&scene);
    let shown = glyphs(&scene);
    let end = shown[1].0.x + shown[1].0.w;
    let (area, blink) = (wishes().caret, testing::next_blink());

    assert!(caret.w > 0.0 && caret.h >= 16.0, "{caret:?}");
    assert!((caret.x - end).abs() <= 2.5, "{caret:?} after {end}");
    assert!(area.is_some(), "the shell is told where it is");
    assert!(blink.is_some(), "and when to show it next");
}

#[test]
fn select_all_paints_the_selection_and_hides_the_caret() {
    let mut scene = Scene::new();
    let value = signal(String::from("hello"));
    mount(&mut scene, field(value), 400.0, 200.0, 1.0);
    press(&mut scene, 210.0, 35.0);

    let command = Modifiers {
        command: true,
        ..Modifiers::default()
    };
    text_input::key(Key::Character('a'), command);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);

    let (caret, selection) = marks(&scene);
    let shown = glyphs(&scene);
    assert_eq!(caret, Rect::default());
    assert!(selection.x <= shown[0].0.x + 0.5);
    assert!(selection.x + selection.w >= shown[4].0.x + shown[4].0.w - 0.5);
    typed(&mut scene, "bye");
    assert_eq!(value.get(), "bye", "typing replaces the selection");
}

#[test]
fn a_field_whose_color_follows_a_signal_writes_and_hints_in_it() {
    let (light, value) = (signal(true), signal(String::from("abc")));
    let ink = move || if light.get() { INK } else { Rgba::WHITE };
    let field = text_input(value)
        .placeholder("Name")
        .color(ink)
        .width(200.0);
    let mut scene = open(column().fill().padding(20.0).child(field));
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    let colors = |scene: &Scene| {
        glyphs(scene)
            .into_iter()
            .map(|(_, color)| color)
            .collect::<Vec<_>>()
    };
    assert_eq!(colors(&scene), [INK; 3]);

    light.set(false);
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    assert_eq!(colors(&scene), [Rgba::WHITE; 3]);
    value.set(String::new());
    flush::flush(&mut scene, 400.0, 200.0, 1.0);
    let faint = Rgba::new(255, 255, 255, 102);
    assert!(
        colors(&scene).iter().all(|color| *color == faint),
        "{:?}",
        colors(&scene)
    );
}
