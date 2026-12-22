use aratu_scene::{
    Atlas, AtlasChange, GlyphId, GlyphStyle, Image, ImageStyle, LayerId, QuadStyle, Rect, Rgba,
    Scene, Transform,
};

use super::{
    BLUE, GLYPH_BYTES, GREEN, RECT_BYTES, RED, TestBackend, WHITE, expect_bytes, expect_draw_calls,
    expect_upload,
};
use crate::SyncStats;

pub(super) fn solid_glyph(
    scene: &mut Scene,
    width: u32,
    height: u32,
    coverage: u8,
    color: Rgba,
) -> GlyphStyle {
    let at = scene
        .atlas
        .allocate(width, height)
        .expect("room in the atlas");
    scene
        .atlas
        .write(at, &vec![coverage; (width * height) as usize]);
    GlyphStyle::new(at[0], at[1], at[2], at[3], color)
}

pub fn a_glyph_is_painted_through_the_atlas<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(10.0, 10.0, 4.0, 4.0), glyph);

    let first = stage.sync(&mut scene);
    expect_bytes::<S>(
        first,
        RECT_BYTES + GLYPH_BYTES + 16 * 4,
        "one glyph and the one shelf in use",
    );
    let shot = stage.screenshot(WHITE);

    expect_draw_calls::<S>(&shot, 1);
    for (x, y) in [(10, 10), (13, 10), (10, 13), (13, 13)] {
        assert_eq!(shot.at(x, y), BLUE, "({x}, {y})");
    }
    for (x, y) in [(9, 10), (14, 10), (10, 9), (10, 14), (2, 2)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
}

pub fn a_moved_glyph_keeps_its_extent_until_hidden<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let style = solid_glyph(&mut scene, 4, 6, 255, BLUE);
    let id = scene[layer]
        .glyphs
        .insert(Rect::new(2.0, 3.0, 4.0, 6.0), style);
    stage.sync(&mut scene);

    scene[layer].glyphs.set_position(id, 12.0, 20.0);
    let moved = stage.sync(&mut scene);
    expect_bytes::<S>(moved, RECT_BYTES, "only the glyph rectangle");
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(2, 3), WHITE, "old position");
    assert_eq!(shot.at(12, 20), BLUE, "new origin");
    assert_eq!(shot.at(15, 25), BLUE, "last pixel");
    assert_eq!(shot.at(16, 25), WHITE, "past the right edge");
    assert_eq!(stage.sync(&mut scene), SyncStats::default(), "idle");

    scene[layer].glyphs.remove(id);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(12, 20), WHITE, "hidden slot");

    scene[layer]
        .glyphs
        .insert(Rect::new(0.0, 0.0, 4.0, 6.0), style);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(0, 0), BLUE, "reused at the origin");
    assert_eq!(shot.at(12, 20), WHITE, "no stale position");
}

pub fn glyph_coverage_scales_the_color<S: TestBackend>() {
    let Some(mut stage) = S::open(16, 16, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 8, 8, 128, Rgba::BLACK);
    scene[layer]
        .glyphs
        .insert(Rect::new(4.0, 4.0, 8.0, 8.0), glyph);

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.screenshot(WHITE).at(8, 8);

    assert_eq!(a, 255);
    assert!(
        (126..=128).contains(&r) && r == g && g == b,
        "got ({r}, {g}, {b})"
    );
}

pub fn glyphs_paint_above_the_quads_of_their_layer<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(8.0, 8.0, 4.0, 4.0), glyph);
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 20.0, 20.0), QuadStyle::fill(RED));

    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    expect_draw_calls::<S>(&shot, 2);
    assert_eq!(shot.at(9, 9), BLUE);
    assert_eq!(shot.at(2, 2), RED);
    assert_eq!(shot.at(25, 25), WHITE);
}

pub fn the_atlas_uploads_only_what_changed<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 64);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    let id = scene[layer]
        .glyphs
        .insert(Rect::new(10.0, 10.0, 4.0, 4.0), glyph);
    stage.sync(&mut scene);
    let idle = stage.sync(&mut scene);
    assert_eq!(idle, SyncStats::default(), "no change");

    solid_glyph(&mut scene, 2, 3, 255, BLUE);
    let rasterized = stage.sync(&mut scene);
    let region = SyncStats {
        bytes: 6,
        writes: 1,
    };
    expect_upload::<S>(rasterized, region, "a two by three region");

    scene[layer].glyphs.set_position(id, 30.0, 30.0);
    let moved = stage.sync(&mut scene);
    let one_rect = SyncStats {
        bytes: RECT_BYTES,
        writes: 1,
    };
    expect_upload::<S>(moved, one_rect, "the glyph's rect");
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(11, 11), WHITE, "where it was");
    assert_eq!(shot.at(31, 31), BLUE, "where it is");
}

pub fn glyphs_survive_the_atlas_filling_up<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 256);
    let layer = scene.push_layer();
    let early = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(2.0, 2.0, 4.0, 4.0), early);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(3, 3), BLUE);

    for _ in 0..3 {
        solid_glyph(&mut scene, 60, 40, 0, BLUE);
    }
    let late = solid_glyph(&mut scene, 10, 30, 255, RED);
    assert!(late.atlas[1] > 64, "far below the first shelf");
    scene[layer]
        .glyphs
        .insert(Rect::new(20.0, 20.0, 4.0, 4.0), late);
    stage.sync(&mut scene);

    let shot = stage.screenshot(WHITE);
    assert_eq!(
        shot.at(3, 3),
        BLUE,
        "the glyph from before the atlas filled up"
    );
    assert_eq!(shot.at(21, 21), RED, "a glyph from the rows used later");
    assert_eq!(shot.at(12, 12), WHITE);
}

fn show_solid(
    scene: &mut Scene,
    layer: LayerId,
    [x, y]: [f32; 2],
    [width, height]: [u32; 2],
    color: Rgba,
) -> GlyphId {
    let style = solid_glyph(scene, width, height, 255, color);
    let rect = Rect::new(x, y, width as f32, height as f32);
    scene[layer].glyphs.insert(rect, style)
}

pub fn glyphs_keep_their_pixels_when_the_atlas_grows<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.make_room([4, 4], []).expect("room in a new atlas");
    show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    show_solid(&mut scene, layer, [100.0, 0.0], [1000, 200], RED);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(3, 3), BLUE);

    let room = scene.make_room([1000, 200], []);
    assert!(matches!(room, Some(AtlasChange::Grown)), "{room:?}");
    let late = solid_glyph(&mut scene, 1000, 200, 255, RED);
    scene[layer]
        .glyphs
        .insert(Rect::new(20.0, 20.0, 4.0, 4.0), late);
    stage.sync(&mut scene);

    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE, "drawn before the atlas grew");
    assert_eq!(shot.at(21, 21), RED, "from the rows it gained");
    assert_eq!(shot.at(12, 12), WHITE);
}

pub fn glyphs_keep_their_pixels_when_the_atlas_is_packed<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.atlas = Atlas::new(1024, 2048);
    let gone = [
        show_solid(&mut scene, layer, [100.0, 0.0], [1000, 90], RED),
        show_solid(&mut scene, layer, [24.0, 2.0], [4, 4], RED),
    ];
    show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    let last = show_solid(&mut scene, layer, [2.0, 20.0], [20, 6], BLUE);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(21, 25), BLUE);
    let before = scene[layer].glyphs.style(last).expect("still there").atlas;

    for id in gone {
        scene[layer].glyphs.remove(id);
    }
    let room = scene.make_room([1000, 100], []);
    assert!(matches!(room, Some(AtlasChange::Packed(_))), "{room:?}");
    let after = scene[layer].glyphs.style(last).expect("still there").atlas;
    assert_ne!(after, before, "the glyph moved in the atlas");
    show_solid(&mut scene, layer, [12.0, 10.0], [4, 4], GREEN);
    stage.sync(&mut scene);

    let shot = stage.screenshot(WHITE);
    for (x, y) in [(2, 2), (5, 5), (2, 20), (21, 25)] {
        assert_eq!(shot.at(x, y), BLUE, "({x}, {y})");
    }
    for (x, y) in [(12, 10), (15, 13)] {
        assert_eq!(shot.at(x, y), GREEN, "({x}, {y})");
    }
    for (x, y) in [(24, 2), (6, 6), (22, 25), (2, 26), (16, 14)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
}

pub fn a_glyph_can_go_where_one_left_before_the_atlas_was_packed<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.atlas = Atlas::new(1024, 4096);
    let tall = show_solid(&mut scene, layer, [100.0, 0.0], [1000, 4000], RED);
    let low = show_solid(&mut scene, layer, [2.0, 2.0], [1020, 60], RED);
    show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    stage.sync(&mut scene);

    scene[layer].glyphs.remove(tall);
    scene[layer].glyphs.remove(low);
    let room = scene.make_room([1000, 100], []);
    assert!(matches!(room, Some(AtlasChange::Packed(_))), "{room:?}");
    assert_eq!(scene.atlas.size(), (1024, 2048), "it shrank");
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE);
    assert_eq!(shot.at(20, 20), WHITE);

    show_solid(&mut scene, layer, [20.0, 20.0], [4, 4], GREEN);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE);
    assert_eq!(shot.at(21, 21), GREEN);
}

pub fn a_glyph_with_no_room_on_screen_comes_back_as_it_was<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.atlas = Atlas::new(1024, 2048);
    let shown = Rect::new(2.0, 2.0, 4.0, 4.0);
    let id = show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    stage.sync(&mut scene);

    scene[layer].glyphs.set_rect(id, Rect::default());
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(3, 3), WHITE);
    for shade in 0..40 {
        let color = Rgba::rgb(shade, 200, 0);
        show_solid(&mut scene, layer, [20.0, 20.0], [100, 30], color);
        stage.sync(&mut scene);
    }

    scene[layer].glyphs.set_rect(id, shown);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE);
    assert_eq!(shot.at(21, 21), Rgba::rgb(39, 200, 0), "the last one above");
}

pub fn a_removed_layer_takes_its_glyphs_along<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 64);
    let [below, above] = [scene.push_layer(), scene.push_layer()];
    show_solid(&mut scene, below, [2.0, 2.0], [4, 4], BLUE);
    show_solid(&mut scene, above, [12.0, 12.0], [4, 4], RED);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(13, 13), RED);

    scene.remove_layer(above);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(13, 13), WHITE, "it left with its layer");
    assert_eq!(shot.at(3, 3), BLUE);

    let again = scene.push_layer();
    show_solid(&mut scene, again, [20.0, 2.0], [4, 4], GREEN);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(21, 3), GREEN);
    assert_eq!(shot.at(13, 13), WHITE, "nor back with the next one");
}

pub fn a_glyph_blends_with_nothing_past_the_atlas_in_use<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 64);
    let layer = scene.push_layer();
    let mut shown: Vec<_> = (0..3)
        .map(|_| {
            let image = Image::new(64, 64, vec![255; 64 * 64 * 4]).expect("four bytes a texel");
            let image = scene.images.insert(image);
            let picture = ImageStyle::new(image.slot(), [0, 0, 64, 64]);
            let rect = Rect::new(12.0, 12.0, 2.0, 2.0);
            (image, scene[layer].pictures.insert(rect, picture))
        })
        .collect();
    stage.sync(&mut scene);
    stage.screenshot(WHITE);
    for (image, picture) in shown.drain(..2) {
        scene[layer].pictures.remove(picture);
        scene.images.remove(image);
    }
    stage.sync(&mut scene);
    stage.screenshot(WHITE);

    let glyph = solid_glyph(&mut scene, 4, 4, 255, Rgba::BLACK);
    scene[layer]
        .glyphs
        .insert(Rect::new(4.0, 4.0, 4.0, 4.0), glyph);
    scene[layer].set_transform(Transform::around([0.0, 0.0], 2.0, 0.0));
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(12, 12), Rgba::BLACK, "inside the glyph");
    for (x, y) in [(12, 15), (15, 12)] {
        let Rgba([shade, ..]) = shot.at(x, y);
        assert!(
            (62..=66).contains(&shade),
            "({x}, {y}) is a quarter of the clear texel past the glyph, not {shade}"
        );
    }
}

pub fn text_that_comes_and_goes_never_mixes<S: TestBackend>() {
    const ROWS: u32 = 6;
    const ROW: u32 = 16;
    const ACROSS: u32 = 240;
    let Some(mut stage) = S::open(ACROSS, ROWS * ROW, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(256, 64);
    let layer = scene.push_layer();
    let letters: Vec<GlyphStyle> = (0..9)
        .map(|at| solid_glyph(&mut scene, 3 + at, 6 + at * 5 % 8, 255, WHITE))
        .collect();
    let mut rows: Vec<Vec<(GlyphId, Rgba)>> = vec![Vec::new(); ROWS as usize];
    let mut seed = 3_u32;
    let mut next = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    };

    for frame in 0..90 {
        for row in [frame % ROWS, (frame * 5 + 1) % ROWS] {
            for (id, _) in std::mem::take(&mut rows[row as usize]) {
                scene[layer].glyphs.remove(id);
            }
            let mut x = 1;
            while x < ACROSS - 12 * 8 {
                let color = Rgba::rgb(next(200) as u8, next(200) as u8, next(200) as u8);
                for _ in 0..1 + next(7) {
                    let letter = letters[next(9) as usize];
                    let [_, _, width, height] = letter.atlas.map(u32::from);
                    let [left, top] = [x as f32, (row * ROW + 1) as f32];
                    let rect = Rect::new(left, top, width as f32, height as f32);
                    let id = scene[layer]
                        .glyphs
                        .insert(rect, GlyphStyle { color, ..letter });
                    rows[row as usize].push((id, color));
                    x += width + 1;
                }
                x += 9;
            }
        }
        stage.sync(&mut scene);

        let shot = stage.screenshot(WHITE);
        for (id, color) in rows.iter().flatten() {
            let Rect { x, y, w, h } = scene[layer].glyphs.rect(*id).expect("still there");
            let [x, y, w, h] = [x, y, w, h].map(|side| side as u32);
            for [x, y] in [[x, y], [x + w - 1, y + h - 1]] {
                let shown = shot.at(x, y);
                let off = (shown.0.iter().zip(color.0)).map(|(a, b)| a.abs_diff(b));
                assert!(
                    off.max() <= Some(1),
                    "frame {frame}, ({x}, {y}): {shown:?} instead of {color:?}"
                );
            }
            for [x, y] in [[x + w, y], [x, y + h], [x, y - 1]] {
                assert_eq!(shot.at(x, y), WHITE, "frame {frame}, ({x}, {y})");
            }
        }
    }
}
