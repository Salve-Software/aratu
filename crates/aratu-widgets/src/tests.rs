use aratu_ui::images::Apart;
use aratu_ui::{Appearance, Config, Element, Moment, Rgba, column, row, text};
use serde_json::{Value, json};

use crate::{Place, Size, Widgets, drawing, get, link, put, shown};

const SAND: Rgba = Rgba([240, 220, 180, 255]);
const NIGHT: Rgba = Rgba([10, 20, 30, 255]);
const SEA: Rgba = Rgba([1, 90, 120, 255]);
const NOON: i64 = 1_768_478_400_000;

const WIDGETS: Widgets = Widgets {
    look,
    all: &[("tide", tide), ("wind", wind)],
};

fn look() -> Config {
    Config {
        background: SAND,
        dark_background: Some(NIGHT),
        ..Config::default()
    }
}

fn tide(place: &mut Place) -> Element {
    let high = Moment::from_unix_millis(NOON + 3_600_000);
    place.changes_at(high);
    place.opens("boats://tides");
    let left = (high.unix_millis() - Moment::now().unix_millis()) / 60_000;
    let buoy = column().width(40.0).height(20.0);
    let buoy = row().height(40.0).child(buoy).child(text("Buoy 7"));
    column()
        .child(text(format!("High in {left} min")).height(30.0))
        .child(link("boats://buoys/7", buoy))
        .child(text(format!("{:?}", place.size())))
}

fn wind(place: &mut Place) -> Element {
    place.background(SEA);
    text(get::<String>("wind").unwrap_or("calm".into()))
}

struct Drawn {
    size: [u32; 2],
    last: [u8; 4],
    told: Value,
}

fn draw(name: &str, appearance: Appearance) -> Option<Drawn> {
    draw_in(&WIDGETS, name, appearance)
}

fn draw_in(widgets: &Widgets, name: &str, appearance: Appearance) -> Option<Drawn> {
    let apart = Apart {
        size: [160.0, 170.0],
        pixels_per_point: 2.5,
        text_scale: 1.0,
        appearance,
        unix_millis: NOON,
    };
    let (image, told) = drawing::draw(widgets, name, Size::Small, &apart)?;
    Some(Drawn {
        size: [image.width(), image.height()],
        last: *image.pixels().last_chunk().expect("a pixel"),
        told: serde_json::to_value(told).expect("a text"),
    })
}

#[test]
fn the_system_is_told_what_a_widget_says_and_where_it_leads() {
    let drawn = draw("tide", Appearance::Light).expect("a widget");
    let told = json!({
        "label": "High in 60 min, Small",
        "background": SAND.0,
        "opens": "boats://tides",
        "changes_at": NOON + 3_600_000,
        "links": [{ "opens": "boats://buoys/7", "label": "Buoy 7", "frame": [0.0, 30.0, 160.0, 40.0] }],
    });
    assert_eq!((drawn.size, drawn.told), ([400, 425], told));
    assert!(
        draw("waves", Appearance::Light).is_none(),
        "one of an older version"
    );
}

#[test]
fn it_has_the_color_of_the_app_or_its_own_behind_it() {
    let behind = |name, appearance| draw(name, appearance).expect("a widget").last;
    assert_eq!(behind("tide", Appearance::Light), SAND.0);
    assert_eq!(behind("tide", Appearance::Dark), NIGHT.0);
    assert_eq!(behind("wind", Appearance::Dark), SEA.0);
    let without_dark_colors = Widgets {
        look: Config::default,
        all: WIDGETS.all,
    };
    let drawn = draw_in(&without_dark_colors, "tide", Appearance::Dark);
    assert_eq!(drawn.expect("a widget").last, Rgba::WHITE.0);
}

#[test]
fn a_size_of_android_is_the_nearest_of_the_three() {
    let sizes = [
        [180.0, 220.0],
        [276.0, 220.0],
        [372.0, 240.0],
        [276.0, 336.0],
    ];
    let of = [Size::Small, Size::Medium, Size::Medium, Size::Large];
    assert_eq!(sizes.map(Size::of), of);
    let on_a_tablet = [[240.0, 240.0], [480.0, 240.0], [480.0, 480.0]];
    assert_eq!(
        on_a_tablet.map(Size::of),
        [Size::Small, Size::Medium, Size::Large]
    );
}

#[test]
fn a_widget_is_tried_with_what_the_app_gave_it() {
    let widget = shown(look, wind, Size::Medium);
    assert_eq!(widget.read(), ["calm"]);
    put("wind", "12 knots");
    assert_eq!(get::<String>("wind").as_deref(), Some("12 knots"));
    assert_eq!(get::<u32>("wind"), None, "it is a text");
    assert_eq!(shown(look, wind, Size::Medium).read(), ["12 knots"]);
    let mut widget = shown(look, tide, Size::Large);
    assert_eq!(widget.read(), ["High in 180 min", "Buoy 7", "Large"]);
    let picture = widget.picture();
    assert_eq!([picture.width(), picture.height()], [1014, 1062]);
    assert_eq!(picture.pixels().last_chunk(), Some(&SAND.0));
    let picture = shown(look, wind, Size::Small).picture();
    assert_eq!(picture.pixels().last_chunk(), Some(&SEA.0));
}
