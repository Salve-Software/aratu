use aratu_components::{Menu, context_menu, icon_button, list_row, menu, menu_item, theme};
use aratu_ui::{
    Appearance, Element, Headless, Icon, Signal, column, element_ref, row, safe_area, scroll,
    signal,
};

use crate::Done;
use crate::ink::{bounds, contrast, frame, middle};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

const DOTS: Icon = Icon::new("");
const SQUARE: Icon =
    Icon::new(r##"<svg viewBox="0 0 24 24" fill="#000"><path d="M4 4H20V20H4Z"/></svg>"##);

fn with_items(phone: Phone, scale: f32, add: impl FnOnce(Menu) -> Menu + 'static) -> Headless {
    let mut app = open(phone, move || {
        let (is_open, anchor) = (signal(false), element_ref());
        let more = icon_button(DOTS, "More", move || is_open.set(true)).reference(anchor);
        let bar = row().child(row().flex(1.0)).child(more);
        column()
            .padding_edges(safe_area)
            .child(bar)
            .child(add(menu(is_open, anchor)))
    });
    enlarge(&mut app, scale);
    app.tap("More");
    app.settle();
    app
}

#[test]
fn a_menu_that_is_open_from_the_first_frame_is_beside_its_button() {
    const WIDTH: f32 = 390.0;
    let mut app = Headless::new(WIDTH, 844.0, 1.0, || {
        let (is_open, anchor) = (signal(true), element_ref());
        let more = icon_button(DOTS, "More", || {}).reference(anchor);
        let bar = row().child(row().flex(1.0)).child(more);
        let options = menu(is_open, anchor).item("Edit", || {});
        let page = column().child(row().height(200.0).shrink(0.0));
        page.child(bar).child(options)
    });
    app.advance(0.05);
    let as_it_comes = frame(&app, "Edit");
    app.settle();
    let [x, y, width, _] = frame(&app, "Edit");
    assert!((244.0..264.0).contains(&y), "{y}");
    assert!(x + width > WIDTH - 20.0, "{x}");
    let moved = [as_it_comes[0] - x, as_it_comes[1] - y].map(f32::abs);
    let grows_in_place = moved.iter().all(|by| *by < 20.0);
    assert!(grows_in_place, "it came from {as_it_comes:?}");
}

#[test]
fn an_empty_element_marks_the_place_of_a_menu() {
    let is_open = signal(false);
    let mut app = open(USUAL, move || {
        let anchor = element_ref();
        let page = column().padding_edges(safe_area);
        let page = page.child(row().height(200.0).shrink(0.0));
        let mark = row()
            .child(row().width(300.0))
            .child(row().reference(anchor));
        page.child(mark)
            .child(menu(is_open, anchor).item("Edit", || {}))
    });
    is_open.set(true);
    app.settle();
    let [x, y, width, _] = frame(&app, "Edit");
    assert!((USUAL.top + 200.0..USUAL.top + 220.0).contains(&y), "{y}");
    assert!((280.0..=300.0).contains(&(x + width)), "{x}, {width}");
}

fn with_menu(phone: Phone, scale: f32, items: Vec<&'static str>, done: Done) -> Headless {
    with_items(phone, scale, move |options| {
        items.iter().fold(options, |options, item| {
            options.item(*item, done.tell(item))
        })
    })
}

#[test]
fn a_double_tap_on_an_item_runs_it_once() {
    let done = Done::new();
    let mut app = with_menu(USUAL, 1.0, vec!["Duplicate", "Delete"], done);
    let [x, y] = middle(frame(&app, "Duplicate"));
    app.tap_at(x, y);
    app.advance(0.05);
    app.tap_at(x, y);
    assert_eq!(done.get(), ["Duplicate"]);
}

const COUNTRIES: [&str; 14] = [
    "Argentina",
    "Bolivia",
    "Brazil",
    "Chile",
    "Colombia",
    "Ecuador",
    "Guyana",
    "Mexico",
    "Panama",
    "Paraguay",
    "Peru",
    "Suriname",
    "Uruguay",
    "Venezuela",
];

#[test]
fn the_last_item_of_a_long_menu_can_be_tapped() {
    let done = Done::new();
    let mut app = with_menu(SMALL, 1.0, COUNTRIES.to_vec(), done);
    let [x, y] = middle(frame(&app, "Bolivia"));
    app.drag([x, y + 350.0], [x, y], 0.3);
    app.settle();
    let last = app.find("Venezuela").map(|last| last.frame);
    let is_there = last.is_some_and(|[_, y, _, height]| y + height <= SMALL.size[1]);
    assert!(
        is_there,
        "the last one is at {last:?}, in a window of {:?}",
        SMALL.size
    );
}

#[test]
fn a_label_of_two_lines_does_not_run_into_the_item_over_it() {
    let done = Done::new();
    let items = vec!["Edit", "Share with other people", "Rename"];
    let mut app = with_menu(USUAL, 2.0, items, done);
    let [x, y, width, height] = frame(&app, "Edit");
    let beside = [x + 90.0, y + 4.0, width - 100.0, height - 4.0];
    let letters = bounds(&mut app, beside, |pixel| pixel[1] < 120);
    assert_eq!(letters, None, "beside a word of four letters");
}

#[test]
fn the_item_that_is_chosen_has_a_check_and_the_names_are_in_line() {
    let order = signal(0);
    let choose = move |at: usize, name: &'static str| {
        menu_item(name, move || order.set(at)).checked(move || order.get() == at)
    };
    let mut app = with_items(USUAL, 1.0, move |options| {
        let options = options.items([choose(0, "By name"), choose(1, "By date")]);
        options.separator().item("Select", || {})
    });
    let selected = |app: &Headless| {
        let read = app.elements().into_iter();
        let mut selected = read.filter(|item| item.state.selected);
        selected.next().map(|item| item.label)
    };
    assert_eq!(selected(&app).as_deref(), Some("By name"));
    let accent = theme::accent().0;
    let has_check = |app: &mut Headless, label: &str| {
        let place = frame(app, label);
        bounds(app, place, |pixel| pixel == accent).is_some()
    };
    assert!(has_check(&mut app, "By name") && !has_check(&mut app, "By date"));
    let ink = theme::text().0;
    let starts = ["By name", "By date", "Select"].map(|label| {
        let place = frame(&app, label);
        bounds(&mut app, place, |pixel| pixel == ink).expect("a name")[0]
    });
    let apart = starts.map(|start| (start - starts[0]).abs());
    assert!(apart.iter().all(|apart| *apart <= 2.0), "{starts:?}");

    app.tap("By date");
    app.settle();
    app.tap("More");
    app.settle();
    assert_eq!(selected(&app).as_deref(), Some("By date"));
}

#[test]
fn a_disabled_item_leaves_the_menu_open() {
    let (done, is_off) = (Done::new(), signal(true));
    let mut app = with_items(USUAL, 1.0, move |options| {
        let share = menu_item("Share", done.tell("share")).icon(SQUARE);
        options.items([share.disabled(is_off), menu_item("Edit", done.tell("edit"))])
    });
    assert!(app.find("Share").expect("an item").state.disabled);
    app.tap("Share");
    app.settle();
    assert_eq!(
        (app.read(), done.get()),
        (vec!["Share".into(), "Edit".into()], vec![])
    );
    is_off.set(false);
    app.settle();
    app.tap("Share");
    app.settle();
    assert_eq!(
        (app.read(), done.get()),
        (vec!["More".into()], vec!["share"])
    );
}

fn edit(options: Menu) -> Menu {
    options.item("Edit", || {})
}

fn delete(options: Menu) -> Menu {
    options.items([menu_item("Delete", || {}).icon(SQUARE).danger()])
}

#[test]
fn a_line_is_only_between_two_items() {
    let height = |add: fn(Menu) -> Menu| {
        let app = with_items(USUAL, 1.0, add);
        let [first, last] = ["Edit", "Delete"].map(|label| frame(&app, label));
        (last[1] - first[1] - first[3]).round()
    };
    assert_eq!(height(|options| delete(edit(options))), 0.0);
    let one = height(|options| delete(edit(options).separator()));
    assert_eq!(one, 13.0);
    let many = |options: Menu| {
        let options = edit(options.separator()).separator().separator();
        delete(options).separator()
    };
    assert_eq!(height(many), one);
}

#[test]
fn every_item_can_be_read_in_light_and_dark() {
    let mut app = with_items(USUAL, 1.0, |options| {
        options.items([
            menu_item("Edit", || {}).icon(SQUARE).checked(true),
            menu_item("Share", || {}).disabled(true),
            menu_item("Delete", || {}).icon(SQUARE).danger(),
        ])
    });
    for appearance in [Appearance::Light, Appearance::Dark] {
        app.set_appearance(appearance);
        for label in ["Edit", "Share", "Delete"] {
            let [x, y, _, height] = frame(&app, label);
            assert!(height >= 44.0);
            let contrast = contrast(&mut app, [x + 44.0, y, 80.0, height]);
            assert!(contrast >= 4.5, "{label}: {contrast} in {appearance:?}");
        }
    }
}

fn boats(done: Done) -> Headless {
    open(USUAL, move || {
        let boat = move |at: usize| {
            let row = list_row(format!("Boat {at}")).on_tap(done.tell("opened"));
            let menu = context_menu(row).item("Rename", done.tell("renamed"));
            let delete = menu_item("Delete", done.tell("deleted")).danger();
            Element::from(menu.separator().items([delete]))
        };
        let boats = scroll().flex(1.0).children((0..40).map(boat));
        column().padding_edges(safe_area).child(boats)
    })
}

#[test]
fn a_long_press_opens_a_menu_where_the_finger_is() {
    let done = Done::new();
    let mut app = boats(done);
    for [x, y] in [[60.0, 100.0], [330.0, 400.0], [195.0, 790.0]] {
        app.press([x, y]);
        app.advance(0.6);
        app.settle();
        app.lift();
        app.settle();
        assert_eq!(app.read(), ["Rename", "Delete"]);
        let (first, last) = (frame(&app, "Rename"), frame(&app, "Delete"));
        let (left, right) = (first[0], first[0] + first[2]);
        assert!(
            left <= x + 1.0 && x - 1.0 <= right,
            "{x} beside {left} to {right}"
        );
        assert!(left >= 8.0 && right <= 382.0);
        let (top, bottom) = (first[1], last[1] + last[3]);
        let away = (top - y).max(y - bottom);
        assert!(
            (8.0..=30.0).contains(&away),
            "{away} from the finger at {y}"
        );
        app.tap_at(5.0, 420.0);
        app.settle();
        assert_eq!(app.read()[0], "Boat 0", "a tap outside closes it");
    }
    assert!(done.get().is_empty());
}

#[test]
fn a_row_with_a_menu_is_tapped_and_scrolled_as_any_other() {
    let done = Done::new();
    let mut app = boats(done);
    app.tap("Boat 1");
    assert_eq!(done.get(), ["opened"]);
    app.hold("Boat 1");
    app.settle();
    app.tap("Rename");
    app.settle();
    assert_eq!(done.get(), ["opened", "renamed"]);
    app.drag([200.0, 600.0], [200.0, 200.0], 0.3);
    app.settle();
    assert!(app.find("Boat 0").is_none());
}

#[test]
fn a_finger_that_moves_after_a_long_press_scrolls_nothing() {
    let mut app = boats(Done::new());
    let before = frame(&app, "Boat 9");
    app.press([200.0, 300.0]);
    app.advance(0.6);
    app.move_finger([200.0, 120.0], 0.3);
    app.lift();
    app.settle();
    app.go_back();
    app.settle();
    assert_eq!(frame(&app, "Boat 9"), before);
}

#[test]
fn a_screen_reader_offers_the_items_of_a_context_menu() {
    let (done, is_off): (Done, Signal<bool>) = (Done::new(), signal(true));
    let mut app = open(USUAL, move || {
        let rename = menu_item("Rename", done.tell("renamed")).disabled(is_off);
        let delete = menu_item("Delete", done.tell("deleted"));
        let row = list_row("Low tide").on_tap(|| {});
        let menu = context_menu(row).items([rename, delete]);
        column().padding_edges(safe_area).child(menu)
    });
    let row = app.find("Low tide").expect("the row");
    assert_eq!(row.actions, ["Rename", "Delete"]);
    app.act("Low tide", "Rename");
    app.act("Low tide", "Delete");
    assert_eq!(done.get(), ["deleted"]);
}

#[test]
fn a_menu_does_not_stay_behind_as_the_window_turns() {
    let mut app = with_menu(USUAL, 1.0, vec!["Edit", "Share"], Done::new());
    app.set_size(844.0, 390.0);
    app.settle();
    let end = app.find("Edit").map(|edit| edit.frame[0] + edit.frame[2]);
    let is_beside = end.is_none_or(|end| (800.0..=844.0).contains(&end));
    assert!(is_beside, "it ends at {end:?}, and the button is at 800");
}
