mod scrolls;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aratu_scene::{Image, Scene};
use aratu_shell::{Access, AccessAction, AccessField, Role, Waker};

use crate::host::{access, flush, rest, text_input, wishes};
use crate::{
    Headless, announce, column, image, list, mount, row, scroll, show, signal, text, text_area,
    text_input,
};

fn read(scene: &mut Scene) -> Vec<(Role, String, String)> {
    flush::flush(scene, 300.0, 400.0, 1.0);
    access::elements()
        .into_iter()
        .filter(|access| access.scroll.is_none())
        .map(|access| (access.role, access.label, access.value))
        .collect()
}

fn named(role: Role, label: &str) -> (Role, String, String) {
    (role, label.to_owned(), String::new())
}

fn find(label: &str) -> Access {
    access::elements()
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
        .child(text("Title").font_size(20.0).line_height(25.0))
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
fn what_is_announced_is_told_once() {
    let mut app = Headless::new(300.0, 400.0, 1.0, || {
        column().child(text("Send").on_tap(|| announce("Message sent")))
    });
    assert!(app.announced().is_empty());
    app.tap("Send");
    assert_eq!(app.announced(), ["Message sent"]);
    assert!(app.announced().is_empty());
}

#[test]
fn a_button_says_the_values_of_what_is_in_it() {
    let mut scene = Scene::new();
    let count = signal(None);
    let bar = row().size(50.0, 4.0).accessibility_label("Progress");
    let button = column()
        .on_tap(|| {})
        .child(row().size(20.0, 20.0).accessibility_value(count))
        .child(text("Inbox"))
        .child(bar.accessibility_value(|| "40%".to_owned()));
    mount(&mut scene, button, 300.0, 400.0, 1.0);
    let expected = named(Role::Button, "Inbox, Progress, 40%");
    assert_eq!(read(&mut scene), [expected]);
    count.set(Some("3".to_owned()));
    let expected = named(Role::Button, "3, Inbox, Progress, 40%");
    assert_eq!(read(&mut scene), [expected]);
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
fn a_control_inside_a_row_that_is_tapped_is_read_after_it() {
    let mut scene = Scene::new();
    let (wifi, edited) = (signal(false), signal(0));
    let row = row()
        .on_tap(|| {})
        .child(column().child(text("Home")).child(text("Connected")))
        .child(
            row()
                .on_tap(move || edited.set(1))
                .accessibility_label("Edit")
                .child(text("…")),
        )
        .child(
            row()
                .on_tap(move || wifi.set(true))
                .size(50.0, 30.0)
                .accessibility_label("Wi-Fi")
                .accessibility_checked(move || wifi.get()),
        );
    mount(&mut scene, column().fill().child(row), 300.0, 400.0, 1.0);

    let names: Vec<_> = read(&mut scene)
        .into_iter()
        .map(|(_, name, _)| name)
        .collect();
    assert_eq!(names, ["Home, Connected", "Edit", "Wi-Fi"]);
    access::perform(find("Edit").id, AccessAction::Activate);
    assert_eq!((edited.get(), wifi.get()), (1, false));
}

#[test]
fn a_reader_moves_a_slider_by_steps_and_does_not_tap_it() {
    let (steps, taps) = (signal(Vec::new()), signal(0));
    let app = Headless::new(300.0, 200.0, 1.0, move || {
        let slider = row().size(200.0, 40.0).accessibility_label("Volume");
        let slider = slider.on_tap(move || taps.update(|taps| *taps += 1));
        let step = move |is_up| steps.update(|steps| steps.push(is_up));
        column().child(slider.on_accessibility_step(step))
    });
    let id = app.find("Volume").expect("the slider").id;
    access::perform(id, AccessAction::Activate);
    access::perform(id, AccessAction::Adjust(true));
    assert_eq!((steps.get(), taps.get()), (vec![true], 0));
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
fn a_field_with_a_label_tells_its_placeholder_while_it_is_empty() {
    let title = signal(String::new());
    let mut app = Headless::new(300.0, 200.0, 1.0, move || {
        let field = text_input(title).placeholder("Moby Dick").width(200.0);
        column().child(field.accessibility_label("Title"))
    });
    let field = app.find("Moby").expect("a field by its placeholder");
    assert_eq!(
        [&field.label, &field.value, &field.hint],
        ["Title", "", "Moby Dick"]
    );
    app.tap("Moby Dick");
    app.type_text("Emma");
    assert!(app.find("Moby Dick").is_none());
    let field = app.find("Title").expect("a field by its label");
    assert_eq!([&field.value, &field.hint], ["Emma", ""]);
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
fn a_button_is_named_by_what_is_read_inside_of_it() {
    let mut scene = Scene::new();
    let pixels = Image::new(1, 1, vec![255; 4]).expect("one texel");
    let cart = image(pixels).size(20.0, 20.0).accessibility_label("Cart");
    let button = row().on_tap(|| {}).child(cart).child(text("Buy"));
    let button = button
        .child(text("decoration").accessibility_hidden())
        .child(row().opacity(0.0).child(text("faded")))
        .child(row().hidden(true).child(text("gone")))
        .child(text(""))
        .child(text("now"));
    mount(&mut scene, button, 300.0, 400.0, 1.0);
    assert_eq!(read(&mut scene), [named(Role::Button, "Cart, Buy, now")]);
}

#[test]
fn a_name_may_follow_a_signal() {
    let mut scene = Scene::new();
    let is_playing = signal(false);
    let name = move || if is_playing.get() { "Pause" } else { "Play" };
    let button = row().size(40.0, 40.0).on_tap(|| {});
    let button = button.accessibility_label(move || name().to_owned());
    mount(&mut scene, button, 300.0, 400.0, 1.0);
    assert_eq!(read(&mut scene), [named(Role::Button, "Play")]);
    is_playing.set(true);
    assert_eq!(read(&mut scene), [named(Role::Button, "Pause")]);
}

#[test]
fn a_name_that_changes_with_nothing_else_is_told() {
    let is_playing = signal(false);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let name = move || String::from(if is_playing.get() { "Pause" } else { "Play" });
        let button = row().size(40.0, 40.0).accessibility_label(name);
        column().fill().child(button)
    });
    let woken = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&woken);
    rest::set_waker(Waker::new(move || flag.store(true, Ordering::SeqCst)));
    app.settle();
    find("Play");
    assert!(wishes::take_requests().says_something_else, "it came");

    wishes::end_call();
    woken.store(false, Ordering::SeqCst);
    is_playing.set(true);
    assert!(woken.load(Ordering::SeqCst));
    assert!(wishes::take_requests().says_something_else);
    find("Pause");
    assert!(!wishes::take_requests().says_something_else);
}

#[test]
fn a_name_is_enough_for_an_element_to_be_read() {
    let mut scene = Scene::new();
    let pixels = Image::new(1, 1, vec![255; 4]).expect("one texel");
    let photo = image(pixels).size(40.0, 40.0).accessibility_label("A crab");
    let bar = row().size(90.0, 4.0).accessibility_label("Progress");
    let bar = bar.accessibility_value(|| "40%".to_owned());
    let stars = row().child(text("*")).child(text("*"));
    let stars = stars.accessibility_label("Two stars");
    let root = column().fill().child(photo).child(bar).child(stars);
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let wanted = [
        named(Role::Image, "A crab"),
        (Role::Text, "Progress".into(), "40%".into()),
        named(Role::Text, "Two stars"),
    ];
    assert_eq!(read(&mut scene), wanted);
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
    flush::flush(&mut scene, 300.0, 400.0, 1.0);

    access::perform(find("Send").id, AccessAction::Activate);
    access::perform(find("Message").id, AccessAction::Activate);
    text_input::type_text("hi");

    assert_eq!(taps.get(), 1);
    assert_eq!(value.get(), "hi", "the field took the focus");
}

#[test]
fn a_field_is_told_with_what_it_takes_to_write_in_it() {
    let mut scene = Scene::new();
    let (name, secret) = (signal(String::new()), signal(String::from("abc")));
    let root = column()
        .fill()
        .child(text_area(name).placeholder("Notes").width(200.0))
        .child(text_input(secret).secure().placeholder("Password"))
        .child(text("Beside"));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let field = |selection, secure, multiline| {
        Some(AccessField {
            selection,
            secure,
            multiline,
        })
    };

    assert_eq!(find("Notes").field, field(None, false, true));
    access::perform(find("Password").id, AccessAction::Activate);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(find("Password").field, field(Some([3, 3]), true, false));
    assert_eq!(find("Notes").field, field(None, false, true));
    assert_eq!(find("Beside").field, None);
}

#[test]
fn an_element_is_told_by_the_part_of_it_in_sight() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = (0..20).map(|at| text(format!("Row {at}")).height(40.0).shrink(0.0));
    let list = scroll().height(100.0).position(position).children(rows);
    let root = column()
        .fill()
        .child(row().height(50.0).shrink(0.0))
        .child(list);
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    let along = |label: &str| {
        let [_, y, _, height] = find(label).frame;
        (y, height)
    };

    assert_eq!(along("Row 1"), (90.0, 40.0));
    assert_eq!(along("Row 2"), (130.0, 20.0), "cut at the foot of the list");
    position.set(30.0);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(along("Row 0"), (50.0, 10.0), "cut under what is above it");
}

#[test]
fn a_text_written_whole_takes_the_place_of_what_a_field_held() {
    let mut scene = Scene::new();
    let (name, city) = (signal(String::from("Ana")), signal(String::new()));
    let root = column()
        .fill()
        .child(text_input(name).placeholder("Name").width(200.0))
        .child(text_input(city).placeholder("City").width(200.0));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let mut write = |label: &str, text: &str| {
        access::perform(find(label).id, AccessAction::SetText(text.to_owned()));
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
        let field = find(label);
        (field.value, field.field.and_then(|field| field.selection))
    };

    let written = write("Name", "Maré\nbaixa 🦀");
    assert_eq!(
        written,
        ("Maré baixa 🦀".into(), None),
        "one line, and no focus"
    );
    assert_eq!(name.get(), "Maré baixa 🦀");
    access::perform(find("City").id, AccessAction::Activate);
    let written = write("City", "Paraty 🦀");
    assert_eq!(
        written,
        ("Paraty 🦀".into(), Some([9, 9])),
        "in UTF-16 units"
    );
    text_input::type_text("!");
    assert_eq!(city.get(), "Paraty 🦀!", "the cursor was left at the end");
    access::perform(
        find("City").id + (1 << 32),
        AccessAction::SetText("no".into()),
    );
    assert_eq!(city.get(), "Paraty 🦀!", "the element of this id is gone");
}

#[test]
fn an_element_that_shows_another_row_is_told_apart_from_what_it_was() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = list(100, 40.0, |index| {
        text(move || format!("Row {}", index.get()))
    });
    let root = column().fill().child(rows.height(80.0).position(position));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let mut labels = std::collections::HashMap::new();

    for scrolled in (0..60).map(|step| f64::from(step) * 40.0) {
        position.set(scrolled);
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
        for one in access::elements() {
            let label = labels.entry((one.id, one.row)).or_insert(one.label.clone());
            assert_eq!(*label, one.label, "at {scrolled}");
        }
    }
    let ids: std::collections::HashSet<_> = labels.keys().map(|(id, _)| id).collect();
    assert!(
        ids.len() < 20 && labels.len() > 60,
        "elements show rows in turns"
    );
}

#[test]
fn a_switch_a_tab_and_a_slider_say_what_they_are_now() {
    let mut scene = Scene::new();
    let (on, picked, level, sending) = (signal(false), signal(0_u32), signal(5_i32), signal(false));
    let tab = move |at: u32| {
        let name = ["Inbox", "Sent"][at as usize];
        row()
            .size(80.0, 30.0)
            .on_tap(move || picked.set(at))
            .accessibility_label(name)
            .accessibility_selected(move || picked.get() == at)
    };
    let root = column()
        .fill()
        .child(
            row()
                .size(100.0, 30.0)
                .on_tap(move || on.update(|on| *on = !*on))
                .accessibility_label("Wi-Fi")
                .accessibility_checked(move || on.get()),
        )
        .child(tab(0))
        .child(tab(1))
        .child(
            row()
                .size(200.0, 30.0)
                .accessibility_label("Volume")
                .accessibility_value(move || format!("{}0%", level.get()))
                .on_accessibility_step(move |up| {
                    level.update(|level| *level += if up { 1 } else { -1 });
                }),
        )
        .child(
            row()
                .size(100.0, 30.0)
                .on_tap(move || sending.set(true))
                .accessibility_label("Send")
                .accessibility_disabled(|| true),
        );
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    let switch = find("Wi-Fi");
    assert_eq!(switch.state.checked, Some(false));
    access::perform(switch.id, AccessAction::Activate);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(find("Wi-Fi").state.checked, Some(true), "read anew");

    assert!(find("Inbox").state.selected && !find("Sent").state.selected);
    access::perform(find("Sent").id, AccessAction::Activate);
    assert!(!find("Inbox").state.selected && find("Sent").state.selected);

    let slider = find("Volume");
    assert!(slider.state.adjustable && slider.role == Role::Button);
    assert_eq!(slider.value, "50%");
    access::perform(slider.id, AccessAction::Adjust(true));
    access::perform(slider.id, AccessAction::Adjust(true));
    access::perform(slider.id, AccessAction::Adjust(false));
    assert_eq!(find("Volume").value, "60%");

    let send = find("Send");
    assert!(send.state.disabled && send.state.checked.is_none());
    access::perform(send.id, AccessAction::Activate);
    assert!(!sending.get(), "what is off does nothing");
    assert!(!find("Wi-Fi").state.disabled);
}

#[test]
fn what_is_in_a_row_offers_its_actions_by_name() {
    let (is_read, archived, opened) = (signal(false), signal(0), signal(0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let name = move || format!("Mark as {}", if is_read.get() { "unread" } else { "read" });
        let more = text("More").accessibility_action("Report", || ());
        let sender = text("Ana").on_tap(move || opened.update(|count| *count += 1));
        let mail = row()
            .child(sender)
            .child(text("See you there"))
            .child(more)
            .accessibility_action("Archive", move || archived.update(|count| *count += 1))
            .accessibility_action(name, move || is_read.update(|is_read| *is_read = !*is_read));
        column().fill().child(mail).child(text("Below"))
    });
    let actions = |app: &Headless, label: &str| app.find(label).expect("a text").actions;
    for label in ["Ana", "See you there"] {
        assert_eq!(actions(&app, label), ["Archive", "Mark as read"]);
    }
    assert_eq!(actions(&app, "More"), ["Report"], "of its own");
    assert!(actions(&app, "Below").is_empty());
    app.act("See you there", "Mark as read");
    assert!(is_read.get());
    app.act("Ana", "Mark as unread");
    app.act("Ana", "Archive");
    assert_eq!((is_read.get(), archived.get(), opened.get()), (false, 1, 0));
}

#[test]
fn what_is_in_a_row_offers_the_actions_of_all_that_is_around_it() {
    let done = signal(Vec::new());
    let app = Headless::new(300.0, 200.0, 1.0, move || {
        let tell = move |what| move || done.update(|done: &mut Vec<&str>| done.push(what));
        let swiped = row().accessibility_action("Delete", tell("deleted"));
        let moved = row().accessibility_action("Move down", tell("moved"));
        let list = scroll().accessibility_action("Turn", tell("turned"));
        list.child(moved.child(swiped.child(text("Tide"))))
    });
    let tide = app.find("Tide").expect("the text");
    assert_eq!(tide.actions, ["Delete", "Move down"]);
    access::perform(tide.id, AccessAction::Perform(1));
    access::perform(tide.id, AccessAction::Perform(0));
    assert_eq!(done.get(), ["moved", "deleted"]);
}

#[test]
fn an_element_that_is_disabled_offers_no_actions() {
    let app = Headless::new(300.0, 400.0, 1.0, || {
        let button = row().size(80.0, 40.0).accessibility_label("Save");
        let button = button.on_tap(|| ()).accessibility_disabled(true);
        column().child(button.accessibility_action("Save a copy", || ()))
    });
    assert!(app.find("Save").expect("the button").actions.is_empty());
}

#[test]
fn what_is_in_a_disabled_element_is_disabled_too() {
    let (is_sending, taps) = (signal(true), signal(0));
    let app = Headless::new(300.0, 400.0, 1.0, move || {
        let clear = row().size(40.0, 40.0).accessibility_label("Clear");
        let clear = clear.on_tap(move || taps.update(|taps| *taps += 1));
        let form = column().child(clear.accessibility_action("Undo", || ()));
        column().child(form.accessibility_disabled(is_sending))
    });
    let clear = app.find("Clear").expect("the button");
    assert!(clear.state.disabled && clear.actions.is_empty());
    access::perform(clear.id, AccessAction::Activate);
    assert_eq!(taps.get(), 0);

    is_sending.set(false);
    let clear = app.find("Clear").expect("the button");
    assert!(!clear.state.disabled && clear.actions == ["Undo"]);
    access::perform(clear.id, AccessAction::Activate);
    assert_eq!(taps.get(), 1);
}

#[test]
fn a_reader_does_not_write_in_a_disabled_field() {
    let (name, is_off) = (signal("Ana".to_owned()), signal(true));
    let app = Headless::new(300.0, 400.0, 1.0, move || {
        let field = text_input(name).accessibility_label("Name").width(200.0);
        column().child(field.accessibility_disabled(is_off))
    });
    let id = app.find("Name").expect("the field").id;
    access::perform(id, AccessAction::Activate);
    access::perform(id, AccessAction::SetText("Bia".into()));
    assert_eq!((app.is_keyboard_shown(), &*name.get()), (false, "Ana"));

    is_off.set(false);
    access::perform(id, AccessAction::Activate);
    access::perform(id, AccessAction::SetText("Bia".into()));
    assert_eq!((app.is_keyboard_shown(), &*name.get()), (true, "Bia"));
}

#[test]
fn what_sticks_out_of_an_element_without_a_size_is_read_and_can_be_tapped() {
    let taps = signal(0);
    let button = move || {
        let button = row().absolute().right(10.0).bottom(10.0).size(40.0, 40.0);
        let button = button.on_tap(move || taps.update(|taps| *taps += 1));
        button.accessibility_label("Up").child(text("arrow"))
    };
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let page = column().flex(1.0).child(text("Page"));
        column().fill().child(page).child(show(|| true, button))
    });
    assert_eq!(app.read(), ["Page", "Up"]);
    app.tap("Up");
    assert_eq!(taps.get(), 1);
}
