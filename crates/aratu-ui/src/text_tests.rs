use aratu_scene::{Rect, Scene};

use crate::{column, host, signal, text};

fn changed_glyph_rects(scene: &mut Scene) -> Vec<Rect> {
    let mut changed = Vec::new();
    scene.layers_mut()[0]
        .glyphs
        .flush_rects(|_, rects| changed.extend(rects.iter().filter(|rect| rect.w > 0.0)));
    changed
}

#[test]
fn a_label_puts_one_glyph_per_character_inside_its_own_box() {
    let mut scene = Scene::new();
    host::mount(
        &mut scene,
        column()
            .fill()
            .padding(10.0)
            .child(text("Hi").font_size(20.0)),
    );
    host::flush(&mut scene, 200.0, 100.0, 1.0);

    let glyphs = changed_glyph_rects(&mut scene);

    assert_eq!(glyphs.len(), 2);
    assert!(glyphs[0].x < glyphs[1].x);
    for glyph in glyphs {
        assert!(glyph.x >= 10.0, "right of the padding: {glyph:?}");
        assert!(
            glyph.y >= 10.0 && glyph.y + glyph.h <= 35.0,
            "in the line: {glyph:?}"
        );
    }
    assert!(scene.atlas.is_dirty(), "the glyphs were rasterized");
}

#[test]
fn reactive_text_is_reshaped_when_its_signal_changes() {
    let count = signal(7);
    let mut scene = Scene::new();
    host::mount(
        &mut scene,
        column().fill().child(text(move || count.get().to_string())),
    );
    host::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(scene.layers()[0].glyphs.len(), 1);

    count.set(128);
    host::flush(&mut scene, 200.0, 100.0, 1.0);

    assert_eq!(scene.layers()[0].glyphs.len(), 3);
}

#[test]
fn a_label_that_only_moves_keeps_its_glyphs_and_rasterizes_nothing() {
    let mut scene = Scene::new();
    host::mount(&mut scene, column().fill().center().child(text("Hi")));
    host::flush(&mut scene, 200.0, 100.0, 1.0);
    let before = changed_glyph_rects(&mut scene);
    scene.atlas.take_dirty();

    host::flush(&mut scene, 200.0, 200.0, 1.0);
    let after = changed_glyph_rects(&mut scene);

    assert_eq!(after.len(), before.len());
    assert_eq!(after[0].y - before[0].y, 50.0, "half of the extra height");
    assert_eq!(after[0].x, before[0].x);
    assert_eq!(scene.layers()[0].glyphs.slots(), 2, "the same two slots");
    assert!(!scene.atlas.is_dirty());
}
