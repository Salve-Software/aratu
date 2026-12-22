use aratu_scene::{GlyphStyle, Rect, Rgba, Scene};

use crate::host::{mounting, placing, surroundings};
use crate::{Align, Element, Headless, Icon, column, icon, row, signal, text};

const FULL: Icon = Icon::new("<svg viewBox='0 0 8 8'><path d='M0 0h8v8H0z'/></svg>");
const TOP: Icon = Icon::new("<svg viewBox='0 0 8 8'><path d='M0 0h8v4H0z'/></svg>");

fn shown(scene: &Scene) -> Vec<(Rect, GlyphStyle)> {
    let layers = scene.layers().iter();
    let glyphs = layers.flat_map(|layer| layer.glyphs.rects().iter().zip(layer.glyphs.styles()));
    let glyphs = glyphs.filter(|(rect, _)| rect.w > 0.0);
    glyphs.map(|(rect, style)| (*rect, *style)).collect()
}

fn mounted(root: Element) -> Scene {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, root);
    placing::flush(&mut scene, 200.0, 100.0, 2.0);
    scene
}

#[test]
fn an_icon_is_as_large_as_told_and_stands_where_layout_puts_it() {
    let scene = mounted(
        column()
            .padding(10.0)
            .align(Align::Start)
            .child(icon(FULL))
            .child(
                row()
                    .gap(4.0)
                    .center()
                    .child(icon(TOP).font_size(16.0).color(Rgba::rgb(9, 8, 7)))
                    .child(text("x").line_height(30.0)),
            ),
    );
    let shown = shown(&scene);
    assert_eq!(shown[0].0, Rect::new(10.0, 10.0, 24.0, 24.0));
    assert_eq!(shown[1].0, Rect::new(10.0, 41.0, 16.0, 8.0));
    assert_eq!(shown[1].1.color, Rgba::rgb(9, 8, 7));
    assert_eq!(shown.len(), 3);
}

#[test]
fn an_icon_that_reads_a_signal_changes_with_it() {
    let (full, ink) = (signal(false), signal(Rgba::BLACK));
    let mut app = Headless::new(100.0, 100.0, 1.0, move || {
        column().align(Align::Start).child(
            icon(move || if full.get() { FULL } else { TOP })
                .font_size(20.0)
                .color(move || ink.get()),
        )
    });
    assert_eq!(shown(app.scene())[0].0, Rect::new(0.0, 0.0, 20.0, 10.0));
    full.set(true);
    ink.set(Rgba::WHITE);
    app.advance(0.01);
    let [(rect, style)] = shown(app.scene())[..] else {
        panic!("one icon")
    };
    assert_eq!(
        (rect, style.color),
        (Rect::new(0.0, 0.0, 20.0, 20.0), Rgba::WHITE)
    );
}

#[test]
fn an_icon_grows_with_the_text_and_is_read_only_by_its_name() {
    let mut app = Headless::new(100.0, 100.0, 1.0, || {
        column()
            .align(Align::Start)
            .child(icon(FULL).font_size(20.0))
            .child(icon(TOP).accessibility_label("Go up"))
    });
    assert_eq!(app.read(), ["Go up"]);
    surroundings::set_text_scale(1.5);
    app.advance(0.01);
    let rect = shown(app.scene())[0].0;
    surroundings::set_text_scale(1.0);
    assert_eq!(rect, Rect::new(0.0, 0.0, 30.0, 30.0));
}

#[test]
fn a_slot_a_text_left_shows_an_icon_and_the_other_way_around() {
    let icons = signal(false);
    let mut app = Headless::new(100.0, 100.0, 1.0, move || {
        column()
            .align(Align::Start)
            .child(crate::show(move || icons.get(), || icon(FULL)))
            .child(crate::show(move || !icons.get(), || text("words")))
    });
    for _ in 0..2 {
        assert_eq!(shown(app.scene()).len(), 5);
        icons.set(true);
        app.advance(0.01);
        assert_eq!(shown(app.scene())[0].0, Rect::new(0.0, 0.0, 24.0, 24.0));
        icons.set(false);
        app.advance(0.01);
        assert_eq!(app.read(), ["words"]);
    }
}
