use std::time::Duration;

use aratu_ui::Headless;

use super::{chart, screen};

/// How many times as large as it fits the chart is shown.
fn larger(app: &Headless) -> f32 {
    let layers = app.scene().layers().iter();
    let scales = layers.map(|layer| layer.placement().transform.scale());
    scales.fold(1.0, f32::max)
}

#[test]
fn the_chart_is_enlarged_moved_and_comes_back() {
    let mut app = Headless::new(402.0, 874.0, 3.0, || screen(vec![chart().into()], None));
    app.pinch([200.0, 420.0], [60.0, 180.0], 0.0, 0.3);
    app.settle();
    let enlarged = larger(&app);
    assert!((2.0..3.2).contains(&enlarged), "{enlarged} times");
    app.drag([200.0, 420.0], [60.0, 420.0], 0.2);
    app.settle();
    assert_eq!(larger(&app), enlarged);
    app.advance(1.0);
    for _ in 0..2 {
        app.tap_at(200.0, 420.0);
    }
    app.settle();
    assert_eq!(larger(&app), 1.0);
}

/// The tallest glyph shown in pixels of the atlas, and how many times as large it shows at most.
fn finest_glyph(app: &Headless) -> (u16, f32) {
    let scene = app.scene();
    let mut finest = (0, 1.0_f32);
    for layer in scene.order().iter().map(|id| &scene[*id]) {
        let store = &layer.glyphs;
        let shown = store.rects().iter().zip(store.styles());
        for (_, style) in shown.filter(|(rect, _)| rect.w > 0.0) {
            finest.0 = finest.0.max(style.atlas[3]);
            finest.1 = finest.1.max(layer.placement().transform.scale());
        }
    }
    finest
}

#[test]
fn the_names_on_the_chart_grow_with_it_and_are_drawn_anew_for_that_size() {
    let mut app = Headless::new(402.0, 874.0, 3.0, || screen(vec![chart().into()], None));
    let (tallest, larger) = finest_glyph(&app);
    assert_eq!(larger, 1.0);
    app.pinch([200.0, 420.0], [60.0, 180.0], 0.0, 0.3);
    app.settle();
    std::thread::sleep(Duration::from_millis(150));
    app.advance(0.02);
    let (finer, enlarged) = finest_glyph(&app);
    assert!(enlarged > 2.0, "the names grow with the chart: {enlarged}");
    let ratio = f32::from(finer) / f32::from(tallest);
    assert!(
        ratio >= enlarged * 0.9,
        "{tallest} to {finer} pixels at {enlarged} times"
    );
}

#[test]
fn the_hint_stays_over_a_photo_enlarged_in_a_gallery() {
    let mut app = Headless::new(402.0, 874.0, 3.0, || screen(vec![chart().into(); 2], None));
    let order = |app: &Headless| {
        let scene = app.scene();
        let layers = || scene.order().iter().map(|id| &scene[*id]).enumerate();
        let hint = layers().rfind(|(_, layer)| !layer.glyphs.is_empty());
        let photo = layers().rfind(|(_, layer)| !layer.pictures.is_empty());
        (hint.expect("the hint").0, photo.expect("a photo").0)
    };
    let (hint, photo) = order(&app);
    assert!(hint > photo, "over it at rest: {hint} and {photo}");
    app.pinch([200.0, 420.0], [60.0, 180.0], 0.0, 0.3);
    app.settle();
    let (hint, photo) = order(&app);
    assert!(hint > photo, "over it enlarged: {hint} and {photo}");
}
