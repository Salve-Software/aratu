//! Which glyphs are drawn, and with how many pictures of each.

use aratu_fonts::Platform;
use aratu_scene::{LayerId, Rect, Scene};

use super::{STYLE, emitted, glyphs, inks, inks_at, mask, sized, with_every_font, with_pictures};
use crate::{Ink, TextSystem, Weight};

/// Puts what a label emitted in a layer of its own, as the host does.
pub(super) fn shown(scene: &mut Scene, inks: &[(Rect, Ink)]) -> LayerId {
    let layer = scene.push_layer();
    for (rect, ink) in inks {
        match ink {
            Ink::Mask(style) => drop(scene[layer].glyphs.insert(*rect, *style)),
            Ink::Color(style) => drop(scene[layer].pictures.insert(*rect, *style)),
        }
    }
    layer
}

/// The texels of every glyph a layer draws.
fn texels(scene: &Scene, layer: LayerId) -> Vec<Vec<u8>> {
    let across = scene.atlas.size().0 as usize;
    let styles = scene[layer].glyphs.styles().iter();
    styles
        .map(|style| {
            let [x, y, width, height] = style.atlas.map(usize::from);
            let rows = (y..y + height).map(|row| &scene.atlas.pixels()[row * across + x..]);
            rows.flat_map(|row| &row[..width]).copied().collect()
        })
        .collect()
}

#[test]
fn seven_styles_of_latin_text_are_all_drawn_on_a_dense_display() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let text: String = (0..3)
        .flat_map(|shift| (33_u8..127).map(move |c| (c - 33 + shift * 31) % 94 + 33))
        .map(char::from)
        .collect();
    let styles = [
        (34.0, Weight::BOLD),
        (22.0, Weight::BOLD),
        (17.0, Weight::SEMIBOLD),
        (17.0, Weight::REGULAR),
        (15.0, Weight::REGULAR),
        (13.0, Weight::REGULAR),
        (11.0, Weight::MEDIUM),
    ];

    for (size, weight) in styles {
        let paragraph = system.paragraph(&text, sized(size, weight));
        let out = inks_at(3.0, &mut system, &paragraph, &mut scene);
        assert_eq!(out.len(), text.len(), "{size} points, weight {}", weight.0);
        shown(&mut scene, &out);
    }
    let (width, height) = scene.atlas.size();
    assert!(width == 1024 && height > 256, "{width} by {height}");
}

#[test]
fn a_dense_display_takes_two_offsets_of_a_glyph_and_others_four() {
    let offsets = |scale: f32, text: &str| {
        let mut system = with_every_font();
        let paragraph = system.paragraph(text, STYLE);
        let out = inks_at(scale, &mut system, &paragraph, &mut Scene::new());
        assert_eq!(out.len(), text.chars().count());
        system.rasters.len()
    };

    for text in ["i", "ו"].map(|letter| letter.repeat(24)) {
        assert_eq!(offsets(2.0, &text), 4, "{text}");
        assert_eq!(offsets(2.625, &text), 2, "{text}");
        assert_eq!(offsets(3.0, &text), 2, "{text}");
    }
}

#[test]
fn glyphs_no_layer_draws_leave_when_the_atlas_fills_up() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let kept = system.paragraph("Kept crab", STYLE);
    let kept = inks(&mut system, &kept, &mut scene);
    let kept = shown(&mut scene, &kept);
    let before = texels(&scene, kept);
    let mut last = None;

    for step in 0..400_u16 {
        let size = 12.0 + f32::from(step) / 8.0;
        let paragraph = system.paragraph("Shell 0123", sized(size, Weight::REGULAR));
        let out = inks(&mut system, &paragraph, &mut scene);
        assert_eq!(out.len(), 9, "at {size} points");
        if let Some(last) = last.replace(shown(&mut scene, &out)) {
            scene.remove_layer(last);
        }
    }

    assert!(scene.atlas.generation() > 2, "packed more than once");
    assert_eq!(scene.atlas.size(), (1024, 2048), "one label at a time");
    assert_eq!(texels(&scene, kept), before);
    let again = system.paragraph("Kept", STYLE);
    let again = emitted(&mut system, &again, &mut scene);
    let styles = scene[kept].glyphs.styles();
    for ((_, style), kept) in again.iter().zip(styles) {
        assert_eq!(style.atlas, kept.atlas, "known where it is now");
    }
}

#[test]
#[ignore = "prints counts and timings, as time_the_first_label"]
fn time_a_screen_of_latin_text() {
    let text = include_str!("../../../../README.md");
    for scale in [2.0, 3.0] {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let mut out = Vec::new();
        let mut spent = std::time::Duration::ZERO;
        let mut drawn = 0;
        for (size, weight) in [
            (28.0, Weight::BOLD),
            (17.0, Weight::SEMIBOLD),
            (16.0, Weight::REGULAR),
            (13.0, Weight::REGULAR),
        ] {
            for line in text.lines().take(60) {
                let mut paragraph = system.paragraph(line, sized(size, weight));
                system.set_width(&mut paragraph, Some(360.0));
                let start = std::time::Instant::now();
                system.emit(&paragraph, 0..paragraph.rows(), scale, &mut scene, &mut out);
                spent += start.elapsed();
                drawn += out.len();
                let out: Vec<_> = out.iter().map(|glyph| (glyph.rect, glyph.ink)).collect();
                shown(&mut scene, &out);
            }
        }
        println!(
            "{scale}x: {drawn} glyphs from {} rasters, {} rows, {spent:?}",
            system.rasters.len(),
            scene.atlas.used_height()
        );
    }
}

#[test]
fn a_glyph_larger_than_any_atlas_leaves_the_rest_of_the_label() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph(".W.", sized(3_000.0, Weight::REGULAR));

    let out = inks(&mut system, &paragraph, &mut Scene::new());

    assert_eq!(out.len(), 2, "both periods");
}

#[cfg(target_os = "macos")]
#[test]
fn color_glyphs_no_layer_shows_leave_past_their_budget() {
    let mut system = with_pictures();
    let mut scene = Scene::new();
    let kept = system.paragraph("🦀", STYLE);
    let kept = inks(&mut system, &kept, &mut scene);
    shown(&mut scene, &kept);
    let mut last = None;

    for size in 40..120_u8 {
        let paragraph = system.paragraph("🎉🎊", sized(f32::from(size), Weight::REGULAR));
        let out = inks(&mut system, &paragraph, &mut scene);
        assert_eq!(out.len(), 2);
        if let Some(last) = last.replace(shown(&mut scene, &out)) {
            scene.remove_layer(last);
        }
        assert!(scene.images.bytes() <= (4 << 20) + 2 * 4 * 240 * 240);
    }

    let Ink::Color(crab) = kept[0].1 else {
        panic!("a color glyph")
    };
    assert!(scene.images.slot(crab.image).is_some());
    assert_eq!(system.rasters.color_bytes(), scene.images.bytes());
}

#[test]
fn each_visible_character_becomes_one_glyph_left_to_right() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();

    let placed = glyphs(&mut system, &mut scene, "a b c");

    assert_eq!(placed.len(), 3, "spaces draw nothing");
    assert!(placed[0].0.x < placed[1].0.x && placed[1].0.x < placed[2].0.x);
    for (rect, _) in &placed {
        assert!(rect.w > 0.0 && rect.h > 0.0);
        assert!(
            rect.y >= 0.0 && rect.y + rect.h <= 20.0,
            "inside the line: {rect:?}"
        );
    }
    assert!(scene.atlas.is_dirty());
}

#[test]
fn a_repeated_glyph_is_rasterized_once() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();

    let placed = glyphs(&mut system, &mut scene, "aa");
    scene.atlas.take_dirty();
    let again = glyphs(&mut system, &mut scene, "a");

    assert_eq!(placed[0].1.atlas, placed[1].1.atlas);
    assert_eq!(again[0].1.atlas, placed[0].1.atlas);
    assert!(!scene.atlas.is_dirty(), "nothing new to rasterize");
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-text time_ -- --ignored --nocapture"]
fn time_the_first_label() {
    use std::time::Instant;

    let start = Instant::now();
    let mut system = TextSystem::new();
    let fonts = start.elapsed();
    let mut scene = Scene::new();
    let shaping = Instant::now();
    let mut paragraph = system.paragraph("Aratu 0 of 180 lit", STYLE);
    let shaped = shaping.elapsed();
    let emitting = Instant::now();
    let mut out = Vec::new();
    system.emit(&paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
    let emitted = emitting.elapsed();
    let again = Instant::now();
    system.set_text(&mut paragraph, "", "Aratu 1 of 180 lit");
    system.emit(&paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
    println!(
        "fonts {fonts:?}, first shape {shaped:?}, first emit {emitted:?}, next label {:?}",
        again.elapsed()
    );
}

#[test]
fn a_denser_display_gets_more_texels_for_the_same_logical_size() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut at = |scale: f32| {
        let paragraph = system.paragraph("M", STYLE);
        let (rect, ink) = inks_at(scale, &mut system, &paragraph, &mut scene)[0];
        (rect, mask(ink))
    };

    let (rect_1x, glyph_1x) = at(1.0);
    let (rect_2x, glyph_2x) = at(2.0);

    assert!(glyph_2x.atlas[2] > glyph_1x.atlas[2], "more texels across");
    assert!((rect_2x.w - rect_1x.w).abs() <= 1.0, "about the same width");
}

#[cfg(target_vendor = "apple")]
#[test]
fn an_emoji_is_a_picture_in_its_own_colors() {
    let mut system = with_pictures().with_platform(Platform {
        installed_fonts: Some(aratu_fonts::installed),
        emoji_metrics: Some(|size| [size + 4.0, 4.0]),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let paragraph = system.paragraph("a🎉🎉", STYLE);
    let inks = inks(&mut system, &paragraph, &mut scene);

    assert_eq!(inks.len(), 3);
    assert!(matches!(inks[0].1, Ink::Mask(_)));
    let (rect, Ink::Color(party)) = inks[1] else {
        panic!("a color glyph")
    };
    assert_eq!(inks[2].1, inks[1].1, "one image for both");
    assert_eq!(scene.images.len(), 1);
    let (_, image) = scene.images.slot(party.image).expect("the emoji's image");
    assert_eq!([image.width(), image.height()], [40, 40], "20 points at 2x");
    assert_eq!(
        [rect.w, rect.h],
        [20.0, 20.0],
        "larger than the text, of 16"
    );
    assert!(
        image
            .pixels()
            .chunks_exact(4)
            .all(|texel| texel[..3].iter().all(|channel| *channel <= texel[3])),
        "premultiplied"
    );
    assert!(image.pixels().chunks_exact(4).any(|texel| texel[3] == 255));
}
