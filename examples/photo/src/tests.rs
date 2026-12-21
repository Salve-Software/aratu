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

#[test]
fn the_hint_stays_over_a_photo_enlarged_in_a_gallery() {
    let mut app = Headless::new(402.0, 874.0, 3.0, || screen(vec![chart().into(); 2], None));
    let order = |app: &Headless| {
        let scene = app.scene();
        let layers = || scene.order().iter().map(|id| &scene[*id]).enumerate();
        let hint = layers()
            .filter(|(_, layer)| !layer.glyphs.is_empty())
            .last();
        let photo = layers()
            .filter(|(_, layer)| !layer.pictures.is_empty())
            .last();
        (hint.expect("the hint").0, photo.expect("a photo").0)
    };
    let (hint, photo) = order(&app);
    assert!(hint > photo, "over it at rest: {hint} and {photo}");
    app.pinch([200.0, 420.0], [60.0, 180.0], 0.0, 0.3);
    app.settle();
    let (hint, photo) = order(&app);
    assert!(hint > photo, "over it enlarged: {hint} and {photo}");
}
