//! Elements with a material of the system behind them.

use aratu_scene::{Layer, NativeViewFrame, Scene};
use aratu_shell::HAS_MATERIALS;

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::native_views;
use crate::{Corners, Element, Headless, Material, Rect, column, row, signal, text};

const SIDE: f32 = 200.0;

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
    let changes = native_views::take_native_view_changes().into_iter();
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
    let rounding = (view.style.corner_radius(), view.style.rounded());
    assert_eq!(rounding, (16.0, Corners::TOP));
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
