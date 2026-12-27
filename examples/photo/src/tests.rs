use aratu::{Headless, ImageSource};

use super::{chart, screen};

const CENTER: [f32; 2] = [200.0, 420.0];

fn open(pages: usize) -> Headless {
    let pictures: Vec<ImageSource> = vec![chart::draw().into(); pages];
    Headless::new(402.0, 874.0, 3.0, move || screen(pictures, None))
}

fn zoom_in(app: &mut Headless) {
    app.pinch(CENTER, [60.0, 180.0], 0.0, 0.3);
    app.settle();
}

fn zoom_of(app: &Headless) -> f32 {
    let layers = app.scene().layers().iter();
    let scales = layers.map(|layer| layer.placement().transform.scale());
    scales.fold(1.0, f32::max)
}

#[test]
fn the_chart_zooms_pans_and_goes_back_with_a_double_tap() {
    let mut app = open(1);
    zoom_in(&mut app);
    let zoom = zoom_of(&app);
    assert!((2.0..3.2).contains(&zoom), "zoomed {zoom} times");
    app.drag(CENTER, [60.0, 420.0], 0.2);
    app.settle();
    assert_eq!(zoom_of(&app), zoom);
    app.advance(1.0);
    for _ in 0..2 {
        app.tap_at(CENTER[0], CENTER[1]);
    }
    app.settle();
    assert_eq!(zoom_of(&app), 1.0);
}

fn tallest_glyph_pixels(app: &Headless) -> u16 {
    let layers = app.scene().layers().iter();
    let glyphs = layers.flat_map(|layer| {
        let glyphs = layer.glyphs.rects().iter().zip(layer.glyphs.styles());
        glyphs.filter(|(rect, _)| rect.w > 0.0)
    });
    glyphs.map(|(_, style)| style.atlas[3]).max().unwrap_or(0)
}

#[test]
fn the_hint_can_be_read_over_sand() {
    let mut app = open(1);
    zoom_in(&mut app);
    zoom_in(&mut app);
    app.drag(CENTER, [340.0, 260.0], 0.2);
    app.settle();
    aratu::explorer::check(&mut app);
}

#[test]
fn the_legend_is_rasterized_again_for_the_zoom() {
    let mut app = open(1);
    let before = tallest_glyph_pixels(&app);
    zoom_in(&mut app);
    app.advance(0.15);
    let after = tallest_glyph_pixels(&app);
    let zoom = zoom_of(&app);
    assert!(
        f32::from(after) >= f32::from(before) * zoom * 0.9,
        "{before} to {after} pixels at {zoom} times"
    );
}

#[test]
fn the_hint_stays_above_a_zoomed_photo() {
    let mut app = open(2);
    let is_hint_above = |app: &Headless| {
        let scene = app.scene();
        let layers = || scene.order().iter().map(|id| &scene[*id]).enumerate();
        let hint = layers().rfind(|(_, layer)| !layer.glyphs.is_empty());
        let photo = layers().rfind(|(_, layer)| !layer.pictures.is_empty());
        hint.expect("the hint").0 > photo.expect("a photo").0
    };
    assert!(is_hint_above(&app));
    zoom_in(&mut app);
    assert!(is_hint_above(&app));
}
