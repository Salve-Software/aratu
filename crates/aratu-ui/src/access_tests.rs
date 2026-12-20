use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{Image, Scene};
use aratu_shell::{Access, Role};

use crate::{column, host, image, mount, row, scroll, signal, text, text_input};

fn read(scene: &mut Scene) -> Vec<(Role, String, String)> {
    host::flush(scene, 300.0, 400.0, 1.0);
    host::access_tree()
        .into_iter()
        .map(|access| (access.role, access.label, access.value))
        .collect()
}

fn named(role: Role, label: &str) -> (Role, String, String) {
    (role, label.to_owned(), String::new())
}

fn find(label: &str) -> Access {
    host::access_tree()
        .into_iter()
        .find(|access| access.label == label)
        .unwrap_or_else(|| panic!("no element named {label:?}"))
}

#[test]
fn texts_are_read_in_order_where_they_are() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .padding(10.0)
        .gap(4.0)
        .child(text("Title").font_size(20.0))
        .child(text("Body"));
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    assert_eq!(
        read(&mut scene),
        [named(Role::Text, "Title"), named(Role::Text, "Body")]
    );
    let [x, y, _, height] = find("Title").frame;
    assert_eq!((x, y, height), (10.0, 10.0, 25.0));
    assert_eq!(find("Body").frame[1], 39.0, "below the title and the gap");
}

#[test]
fn a_button_is_named_by_the_texts_inside_it() {
    let mut scene = Scene::new();
    let button = row()
        .on_tap(|| {})
        .child(text("Save"))
        .child(column().child(text("as draft")));
    mount(&mut scene, column().fill().child(button), 300.0, 400.0, 1.0);

    assert_eq!(read(&mut scene), [named(Role::Button, "Save, as draft")]);
}

#[test]
fn a_field_is_named_by_its_placeholder_and_valued_by_its_text() {
    let mut scene = Scene::new();
    let value = signal(String::from("Ana"));
    let root = column()
        .fill()
        .child(text_input(value).placeholder("Your name").width(200.0));
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    assert_eq!(
        read(&mut scene),
        [(Role::TextField, "Your name".into(), "Ana".into())]
    );
}

#[test]
fn a_given_name_and_role_take_the_place_of_the_natural_ones() {
    let mut scene = Scene::new();
    let pixels = Image::new(1, 1, vec![255; 4]).expect("one texel");
    let root = column()
        .fill()
        .child(text("Settings").accessibility_role(Role::Header))
        .child(
            image(pixels)
                .size(40.0, 40.0)
                .accessibility_role(Role::Image)
                .accessibility_label("Ana's avatar"),
        )
        .child(
            row()
                .on_tap(|| {})
                .accessibility_label("Close")
                .child(text("×")),
        );
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    assert_eq!(
        read(&mut scene),
        [
            named(Role::Header, "Settings"),
            named(Role::Image, "Ana's avatar"),
            named(Role::Button, "Close"),
        ]
    );
}

#[test]
fn an_image_with_no_name_and_a_hidden_subtree_are_left_out() {
    let mut scene = Scene::new();
    let pixels = Image::new(1, 1, vec![255; 4]).expect("one texel");
    let root = column()
        .fill()
        .child(image(pixels).size(40.0, 40.0))
        .child(column().accessibility_hidden().child(text("decoration")))
        .child(text("kept"));
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    assert_eq!(read(&mut scene), [named(Role::Text, "kept")]);
}

#[test]
fn content_scrolled_out_of_its_scroll_element_is_left_out() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = (0..20).map(|index| text(format!("Row {index}")).height(40.0));
    let root = column()
        .fill()
        .child(scroll().height(100.0).position(position).children(rows));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let before = read(&mut scene);

    position.set(400.0);
    let after = read(&mut scene);

    assert_eq!(
        before.len(),
        3,
        "rows 0 to 2 show in 100 points: {before:?}"
    );
    assert_eq!(after.first(), Some(&named(Role::Text, "Row 10")));
    assert_eq!(find("Row 10").frame[1], 0.0, "moved up by the scroll");
}

#[test]
fn activating_a_button_taps_it_and_a_field_takes_the_focus() {
    let mut scene = Scene::new();
    let taps = Rc::new(Cell::new(0));
    let value = signal(String::new());
    let root = column()
        .fill()
        .child(
            row()
                .on_tap({
                    let taps = Rc::clone(&taps);
                    move || taps.set(taps.get() + 1)
                })
                .child(text("Send")),
        )
        .child(text_input(value).placeholder("Message").width(200.0));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    host::flush(&mut scene, 300.0, 400.0, 1.0);

    host::activate(find("Send").id);
    host::activate(find("Message").id);
    host::type_text("hi");

    assert_eq!(taps.get(), 1);
    assert_eq!(value.get(), "hi", "the field took the focus");
}
