//! Elements with a material of the system behind them.

use aratu_scene::{Layer, NativeViewFrame, Scene};
use aratu_shell::{Appearance, Config, HAS_MATERIALS, Preferences};

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::wishes::take_requests;
use crate::host::{environment, native_views};
use crate::{
    Corners, Element, Headless, Insets, Material, Rect, Rgba, column, element_ref, row, scroll,
    show, signal, text,
};

const SIDE: f32 = 200.0;
const LESS_GLASS: Preferences = Preferences {
    reduced_transparency: true,
    ..Preferences::NONE
};

fn open(content: impl FnOnce() -> Element) -> Headless {
    let mut app = Headless::new(SIDE, SIDE, 1.0, content);
    app.settle();
    app
}

fn views(scene: &Scene) -> Vec<NativeViewFrame> {
    let layers = scene.order().iter().map(|id| &scene[*id]);
    layers.filter_map(Layer::native_view).collect()
}

fn changes() -> Vec<(u32, String)> {
    let changes = take_requests().native_views.into_iter();
    changes
        .map(|(number, view)| (number, format!("{view:?}")))
        .collect()
}

fn shows(number: u32, material: Material) -> (u32, String) {
    (number, format!("Some({material:?})"))
}

fn bar() -> Element {
    row().size(120.0, 40.0).padding(10.0).background(RED)
}

#[test]
fn only_the_background_shows_where_the_system_has_no_material() {
    let app = open(|| column().child(bar().material(Material::GLASS)));
    let fill = quad_at(app.scene(), 60.0, 20.0).1.fill;
    assert_eq!(views(app.scene()).is_empty(), !HAS_MATERIALS);
    assert_eq!(fill == RED, !HAS_MATERIALS);
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_material_fills_the_element_and_is_under_what_is_in_it() {
    let sheet = bar().radius(16.0).corners(Corners::TOP);
    let sheet = sheet.material(Material::BAR).child(text("Words"));
    let app = open(|| column().fill().background(BLUE).child(sheet));
    let scene = app.scene();
    let [view] = views(scene)[..] else {
        panic!("one material");
    };
    assert_eq!(view.rect, Rect::new(0.0, 0.0, 120.0, 40.0));
    assert_eq!(view.style.radii().to_array(), [16.0, 16.0, 0.0, 0.0]);
    assert_eq!(changes(), [shows(view.number, Material::BAR)]);
    let layers = || scene.order().iter().map(|id| &scene[*id]);
    let place = |is_it: &dyn Fn(&Layer) -> bool| layers().position(is_it);
    let blue = |layer: &Layer| layer.quads.styles().iter().any(|it| it.fill == BLUE);
    let (under, own) = (place(&blue), place(&|layer| layer.native_view().is_some()));
    let over = place(&|layer| !layer.glyphs.rects().is_empty());
    assert!(under <= own && own < over, "{under:?} {own:?} {over:?}");
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_material_takes_no_touches_and_is_not_read() {
    let taps = signal(0);
    let button = bar().material(Material::GLASS).child(text("Back"));
    let button = button.on_tap(move || taps.update(|taps| *taps += 1));
    let plain = bar().material(Material::GLASS);
    let mut app = open(|| column().child(button).child(plain));
    assert_eq!(native_views::native_view_at(app.scene(), 60.0, 5.0), None);
    assert_eq!(native_views::native_view_hit_areas(app.scene()), []);
    let read = app.elements().into_iter().map(|read| read.label);
    assert_eq!(read.collect::<Vec<_>>(), ["Back"]);
    app.tap_at(60.0, 5.0);
    assert_eq!(taps.get(), 1);
}

#[cfg(target_vendor = "apple")]
#[test]
fn glass_that_answers_to_a_finger_is_found_under_its_words() {
    let taps = signal(0);
    let glass = Material::GLASS.interactive();
    let button = || bar().child(row().size(20.0, 20.0).background(BLUE));
    let button = button().on_tap(move || taps.update(|taps| *taps += 1));
    let mut app = open(|| {
        let page = column().padding(10.0).gap(10.0);
        page.child(button.material(glass))
            .child(bar().material(Material::GLASS))
    });
    let number = views(app.scene())[0].number;
    let found = |app: &Headless, y: f32| native_views::glass_at(app.scene(), 25.0, y);
    assert_eq!(found(&app, 30.0), Some((number, [15.0, 20.0])));
    assert_eq!(found(&app, 80.0), None, "it answers to no finger");
    assert_eq!(found(&app, 150.0), None, "outside");
    assert_eq!(native_views::native_view_at(app.scene(), 25.0, 30.0), None);
    app.tap_at(25.0, 30.0);
    assert_eq!(taps.get(), 1);
    app.set_reduced_transparency(true);
    assert_eq!(found(&app, 30.0), None, "it is a color");
    let app = open(|| column().child(bar().material(Material::BAR.interactive())));
    assert_eq!(found(&app, 10.0), None, "a blur has nothing to show it");
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_material_that_follows_a_signal_changes_where_it_is() {
    let tint = signal(GREEN);
    let mut app = open(|| {
        let glass = move || Material::GLASS.tint(tint.get());
        column().child(bar().material(glass))
    });
    assert_eq!(changes(), [shows(0, Material::GLASS.tint(GREEN))]);
    tint.set(BLUE);
    app.settle();
    assert_eq!(changes(), [shows(0, Material::GLASS.tint(BLUE))]);
    tint.set(RED);
    tint.set(BLUE);
    app.settle();
    assert_eq!(changes(), [shows(0, Material::GLASS.tint(BLUE))]);
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_material_is_a_color_for_who_wants_nothing_to_shine_through() {
    let ground = signal(GREEN);
    let page = move || {
        let bar = bar()
            .background(move || ground.get())
            .material(Material::BAR);
        column().child(bar.radius(8.0).child(text("Words")))
    };
    let fill = |app: &Headless| quad_at(app.scene(), 60.0, 4.0).1.fill;
    let mut app = open(page);
    let glass = views(app.scene());
    let number = glass[0].number;
    assert_eq!(changes(), [shows(number, Material::BAR)]);

    app.set_reduced_transparency(true);
    assert_eq!((views(app.scene()), fill(&app)), (vec![], GREEN), "at once");
    assert_eq!(changes(), [(number, "None".to_owned())]);
    let style = quad_at(app.scene(), 60.0, 4.0).1;
    assert_eq!(style.radii().to_array(), [8.0; 4]);
    ground.set(BLUE);
    app.settle();
    assert_eq!((fill(&app), changes()), (BLUE, vec![]));

    app.set_reduced_transparency(false);
    assert_eq!(views(app.scene()), glass, "as it was");
    assert_eq!(changes(), [shows(number, Material::BAR)]);

    Headless::set_preferences(LESS_GLASS);
    let opened = open(page);
    Headless::set_preferences(Preferences::NONE);
    assert_eq!((views(opened.scene()), fill(&opened)), (vec![], BLUE));
}

#[cfg(target_vendor = "apple")]
#[test]
fn nothing_shines_through_the_color_of_a_material() {
    let half = |Rgba([red, green, blue, _]): Rgba| Rgba::new(red, green, blue, 128);
    let plain = || row().size(120.0, 40.0);
    let [light, dark] = [Rgba::WHITE, Rgba::BLACK];
    let faint = plain().background(half(RED)).material(Material::BAR);
    let cases = [
        (plain().material(Material::GLASS), [light, dark]),
        (plain().material(Material::GLASS.tint(RED)), [RED; 2]),
        (
            plain().background(BLUE).material(Material::GLASS.tint(RED)),
            [BLUE; 2],
        ),
        (faint, [light, dark].map(|window| half(RED).over(window))),
    ];
    let config = Config {
        dark_background: Some(dark),
        ..Config::default()
    };
    for (bar, expected) in cases {
        Headless::set_preferences(LESS_GLASS);
        let mut app = open(|| column().child(bar));
        Headless::set_preferences(Preferences::NONE);
        environment::set_colors(&config);
        let seen = [Appearance::Light, Appearance::Dark].map(|appearance| {
            app.set_appearance(appearance);
            quad_at(app.scene(), 60.0, 20.0).1.fill
        });
        assert_eq!(seen, expected);
        assert!(seen.iter().all(|fill| fill.0[3] == 255));
    }
}

#[cfg(target_vendor = "apple")]
#[test]
fn the_color_of_a_material_has_the_border_of_its_element() {
    let color = signal(BLUE);
    let mut app = open(move || {
        let bar = bar().border(2.0, move || color.get());
        column().child(bar.material(Material::BAR))
    });
    app.set_reduced_transparency(true);
    let line = |app: &Headless| {
        let style = quad_at(app.scene(), 60.0, 20.0).1;
        (style.fill, style.border_width(), style.border_color)
    };
    assert_eq!(line(&app), (RED, 2.0, BLUE));
    color.set(GREEN);
    app.settle();
    assert_eq!(line(&app), (RED, 2.0, GREEN));
}

#[cfg(target_vendor = "apple")]
#[test]
fn the_color_of_a_material_leaves_room_for_the_line_at_a_side_of_its_element() {
    let color = signal(BLUE);
    let below = Insets {
        bottom: 4.0,
        ..Insets::default()
    };
    let mut app = open(move || {
        let bar = bar().border_edges(below, move || color.get());
        column().child(bar.material(Material::BAR))
    });
    app.set_reduced_transparency(true);
    let down = |app: &Headless| [35.0, 38.0].map(|y| quad_at(app.scene(), 60.0, y).1.fill);
    assert_eq!(down(&app), [RED, BLUE]);
    color.set(GREEN);
    app.settle();
    assert_eq!(down(&app), [RED, GREEN]);
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_covered_material_that_leaves_or_changes_asks_for_no_view() {
    let (is_shown, tint) = (signal(true), signal(RED));
    let mut app = open(move || {
        let glass = move || Material::GLASS.tint(tint.get());
        column().child(show(
            move || is_shown.get(),
            move || row().size(120.0, 40.0).material(glass),
        ))
    });
    app.set_reduced_transparency(true);
    drop(changes());
    tint.set(GREEN);
    app.settle();
    assert_eq!(quad_at(app.scene(), 60.0, 20.0).1.fill, GREEN);
    is_shown.set(false);
    app.settle();
    assert_eq!(changes(), []);
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_bar_of_glass_that_was_pulled_is_under_its_words_again() {
    let top = signal(0.0);
    let glass = bar().material(Material::GLASS).child(text("Back"));
    let glass = glass.margin_edges(move || Insets::top(top.get()));
    let mut app = open(|| column().child(bar()).child(glass));
    for margin in [-40.0, 0.0, -40.0, 0.0] {
        top.set(margin);
        app.settle();
        let scene = app.scene();
        let layers = || scene.order().iter().map(|id| &scene[*id]);
        let view = layers().position(|layer| layer.native_view().is_some());
        let words = layers().position(|layer| !layer.glyphs.is_empty());
        assert!(view.is_some() && view < words, "{view:?} {words:?}");
    }
}

#[cfg(target_vendor = "apple")]
#[test]
fn what_gets_a_color_by_hand_in_glass_that_scrolls_is_not_where_the_thumb_is() {
    let dot = element_ref();
    let glass = bar().child(row().size(20.0, 20.0).reference(dot));
    let page = scroll().fill().scroll_indicator(BLUE);
    let page = page.child(glass.material(Material::GLASS));
    let mut app = open(|| page.child(row().height(900.0)));
    dot.node().expect("it is mounted").set_background(GREEN);
    app.settle();
    assert_eq!(quad_at(app.scene(), 20.0, 20.0).1.fill, GREEN);
}
