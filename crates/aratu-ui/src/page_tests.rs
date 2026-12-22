//! Long pages, whose scene holds only what is near sight.

use std::time::{Duration, Instant};

use aratu_scene::{Rect, Scene};

use crate::host::{baking, glide, mounting, placing, scrolling, testing, writing};
use crate::{
    Element, Rgba, Signal, column, fling, horizontal_scroll, image, mount, row, scroll, signal,
    text, text_area,
};

const VIEW: (f32, f32) = (400.0, 800.0);

/// A paragraph of nine sentences, some eleven rows on a phone.
fn paragraph() -> String {
    "The aratu is a crab of the mangroves, and it climbs. ".repeat(9)
}

fn body(content: String) -> Element {
    text(content).font_size(16.0).line_height(24.0)
}

fn flush(scene: &mut Scene) {
    placing::flush(scene, VIEW.0, VIEW.1, 3.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, VIEW.0, VIEW.1, 3.0);
    scene
}

fn glyphs(scene: &Scene) -> usize {
    scene.layers().iter().map(|layer| layer.glyphs.len()).sum()
}

/// Where the glyphs in sight are in the window.
fn in_sight(scene: &Scene) -> Vec<Rect> {
    let mut shown = Vec::new();
    for layer in scene.order().iter().map(|id| &scene[*id]) {
        let place = layer.placement();
        let clip = place.clip.unwrap_or(Rect::new(0.0, 0.0, VIEW.0, VIEW.1));
        for rect in layer.glyphs.rects().iter().filter(|rect| rect.w > 0.0) {
            let [x, y] = [rect.x + place.offset[0], rect.y + place.offset[1]];
            let across = x < clip.x + clip.w && x + rect.w > clip.x;
            if across && y < clip.y + clip.h && y + rect.h > clip.y {
                shown.push(rect.at(x, y));
            }
        }
    }
    shown
}

/// The rows of 24 points in sight that have no glyph, of a text that starts at `top`.
fn bare_rows(scene: &Scene, top: f32, rows: usize) -> Vec<usize> {
    let shown = in_sight(scene);
    let bare = (0..rows).filter(|row| {
        let middle = top + *row as f32 * 24.0 + 12.0;
        let seen = (0.0..VIEW.1).contains(&middle);
        let has = |glyph: &Rect| glyph.y < middle + 8.0 && glyph.y + glyph.h > middle - 8.0;
        seen && !shown.iter().any(has)
    });
    bare.collect()
}

/// A single text of so many rows, each a line of its own.
fn lines(rows: usize) -> Element {
    let line = |row: usize| format!("{row} rows down the mangrove");
    body((0..rows).map(line).collect::<Vec<_>>().join("\n"))
}

#[test]
fn a_long_text_has_only_the_rows_near_sight_in_the_scene() {
    let position = signal(0.0);
    let mut scene = open(scroll().fill().position(position).child(lines(2_000)));
    let full = in_sight(&scene).len();
    assert_eq!(bare_rows(&scene, 0.0, 2_000), []);
    assert!(
        glyphs(&scene) < 2 * full,
        "{} of {full} in sight",
        glyphs(&scene)
    );

    for at in [0.5, 300.0, 1_300.0, 20_000.0, 19_990.0, 47_200.0, 100.0] {
        position.set(at);
        flush(&mut scene);
        assert_eq!(bare_rows(&scene, -at as f32, 2_000), [], "at {at}");
        assert!(
            glyphs(&scene) < 3 * full,
            "{} glyphs at {at}",
            glyphs(&scene)
        );
    }
}

/// Every glyph and picture there is, in hundredths of a point of the window.
fn marks(scene: &Scene) -> Vec<[i64; 4]> {
    let mut marks = Vec::new();
    for layer in scene.layers() {
        let [x, y] = layer.placement().offset;
        let rects = layer.glyphs.rects().iter().chain(layer.pictures.rects());
        let rects = rects.filter(|rect| rect.w > 0.0);
        marks.extend(rects.map(|rect| {
            [rect.x + x, rect.y + y, rect.w, rect.h].map(|side| (side * 100.0).round() as i64)
        }));
    }
    marks.sort_unstable();
    marks
}

#[test]
fn rows_come_and_go_as_a_long_text_moves_back_and_forth() {
    let (position, above) = (signal(0.0), signal(0.0_f32));
    let page = move || {
        let line = |row: usize| format!("{row} 🦀 down the mangrove");
        let rows = (0..600).map(line).collect::<Vec<_>>().join("\n");
        let space = row().height(move || above.get()).shrink(0.0);
        let page = scroll().fill().position(position).child(space);
        page.child(body(rows).shrink(0.0))
    };
    testing::set_culling(false);
    let all = marks(&open(page()));
    mounting::reset();
    testing::set_culling(true);
    let mut scene = open(page());
    let shown = |marks: Vec<[i64; 4]>, by: i64| {
        let moved = marks.into_iter().map(move |[x, y, w, h]| [x, y + by, w, h]);
        let seen = moved.filter(|[_, y, _, h]| *y < 80_000 && y + h > 0);
        seen.collect::<Vec<_>>()
    };

    let mut seed = 3_u32;
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        f64::from((seed >> 16) % below)
    };
    let mut at = 6_000.0;
    for step in 0..400 {
        at += match step % 20 {
            0 => random(4_000) - 2_000.0,
            _ => random(300) - 150.0,
        };
        at = at.clamp(0.0, 13_000.0);
        position.set(at);
        if step % 7 == 0 {
            above.set(random(90) as f32);
        }
        flush(&mut scene);
        let by = (f64::from(above.get()) - at) as i64 * 100;
        let (here, whole) = (marks(&scene), shown(all.clone(), by));
        assert!(here.len() < 2 * whole.len(), "{} marks", here.len());
        assert_eq!(shown(here, 0), whole, "step {step}, at {at}");
    }
}

#[test]
fn short_texts_come_and_go_whole() {
    let position = signal(0.0);
    let label = |at: usize| body(format!("Label {at}"));
    let labels = (0..2_000).map(label);
    let mut scene = open(scroll().fill().position(position).children(labels));
    assert!(glyphs(&scene) < 60 * 10, "{} glyphs", glyphs(&scene));

    let mut slots = 0;
    for step in 0..400 {
        position.set(f64::from(step) * 90.0);
        flush(&mut scene);
        assert_eq!(
            bare_rows(&scene, step as f32 * -90.0, 2_000),
            [],
            "step {step}"
        );
        slots = scene
            .layers()
            .iter()
            .map(|layer| layer.glyphs.slots())
            .sum();
    }
    assert!(
        slots < 120 * 10,
        "{slots} slots: what leaves makes room for what comes"
    );
}

#[test]
fn a_text_thrown_past_is_in_the_scene_before_it_shows() {
    let position = signal(0.0);
    let mut scene = open(scroll().fill().position(position).child(lines(4_000)));
    fling(position, 9_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));

    let mut wakes = 0;
    while baking::is_told() {
        let due = glide::glide_due().expect("something is on its way");
        let wait = due.saturating_duration_since(Instant::now());
        assert_eq!(
            testing::bare_for(wait),
            0,
            "steps with a row missing, wake {wakes}"
        );
        testing::pass(wait.max(Duration::from_millis(1)));
        baking::catch_up(Instant::now());
        flush(&mut scene);
        wakes += 1;
        assert!(wakes < 200, "it never ends");
    }
    let at = position.get();
    assert!(at > 4_000.0 && wakes < 20, "{wakes} wakes to {at}");
    assert_eq!(bare_rows(&scene, -at as f32, 4_000), []);
}

#[test]
fn a_carousel_in_a_page_is_lit_as_the_page_comes_to_it() {
    let (down, across) = (signal(0.0), signal(0.0));
    let card = |at: usize| {
        row()
            .size(300.0, 100.0)
            .shrink(0.0)
            .child(body(format!("Card {at}")))
    };
    let cards = horizontal_scroll()
        .position(across)
        .children((0..100).map(card));
    let page = scroll().fill().position(down);
    let page = page.child(row().height(3_000.0).shrink(0.0)).child(cards);
    let mut scene = open(page.child(row().height(3_000.0).shrink(0.0)));
    assert_eq!(glyphs(&scene), 0, "far below");

    across.set(6_000.0);
    flush(&mut scene);
    assert_eq!(glyphs(&scene), 0, "wherever it is scrolled");
    down.set(2_500.0);
    flush(&mut scene);
    let shown = in_sight(&scene);
    assert_eq!(shown.len(), 2 * 6, "Card 20 and Card 21: {shown:?}");
    assert!(glyphs(&scene) < 6 * 6, "{} glyphs", glyphs(&scene));

    down.set(0.0);
    flush(&mut scene);
    assert_eq!(glyphs(&scene), 0, "gone again");
}

#[test]
fn an_element_moved_into_sight_brings_its_text() {
    let by = signal(0.0_f32);
    let far = body("From far away".into()).offset(move || [0.0, by.get()]);
    let page = scroll().fill().child(row().height(5_000.0).shrink(0.0));
    let mut scene = open(page.child(column().child(far)));
    assert_eq!(in_sight(&scene).len(), 0);

    by.set(-4_600.0);
    flush(&mut scene);
    assert_eq!(in_sight(&scene).len(), 11);
}

#[test]
fn a_long_area_in_a_page_holds_only_what_is_near_sight() {
    let value: Signal<String> = signal(vec!["a row of text"; 3_000].join("\n"));
    let position = signal(30_000.0);
    let area = text_area(value).font_size(16.0).line_height(24.0);
    let mut scene = open(scroll().fill().position(position).child(area));
    assert_eq!(bare_rows(&scene, -30_000.0, 3_000), []);
    assert!(glyphs(&scene) < 100 * 13, "{} glyphs", glyphs(&scene));

    testing::press(&mut scene, 60.0, 300.0);
    writing::type_text("written here ");
    flush(&mut scene);
    let caret = writing::caret().0.expect("a caret");
    assert!((250.0..350.0).contains(&caret[1]), "{caret:?} did not move");
    assert_eq!(bare_rows(&scene, -30_000.0, 3_000), []);
}

#[test]
fn an_image_is_made_when_it_comes_near_sight_and_let_go_when_it_leaves() {
    let position = signal(0.0);
    let picture = |at: usize| {
        let texels = vec![at as u8; 400 * 400 * 4];
        let pixels = aratu_scene::Image::new(400, 400, texels).expect("four bytes a texel");
        image(pixels).size(400.0, 400.0).shrink(0.0)
    };
    let mut scene = open(
        scroll()
            .fill()
            .position(position)
            .children((0..60).map(picture)),
    );
    let pictures = |scene: &Scene| -> usize {
        scene
            .layers()
            .iter()
            .map(|layer| layer.pictures.len())
            .sum()
    };
    assert_eq!(pictures(&scene), 3, "two in sight and the next");
    assert_eq!(scene.images.len(), 3);

    for step in 1..=50 {
        position.set(f64::from(step) * 400.0);
        flush(&mut scene);
        assert!((3..=5).contains(&pictures(&scene)), "{}", pictures(&scene));
    }
    let spare = 16 << 20;
    assert!(
        scene.images.bytes() <= spare + 5 * 400 * 400 * 4,
        "the rest was let go"
    );
}

#[test]
fn a_gallery_of_photos_that_grow_has_only_those_near_sight_in_the_scene() {
    let position = signal(0.0);
    let photo = |at: usize| {
        let texels = vec![at as u8; 64 * 64 * 4];
        let pixels = aratu_scene::Image::new(64, 64, texels).expect("four bytes a texel");
        let photo = image(pixels).size(VIEW.0, VIEW.1).shrink(0.0);
        photo.scale(move || if at == 7 { 2.0 } else { 1.0 })
    };
    let photos = (0..200).map(photo);
    let gallery = horizontal_scroll()
        .fill()
        .position(position)
        .children(photos);
    let mut scene = open(gallery);
    let pictures = |scene: &Scene| -> usize {
        let layers = scene.layers().iter();
        layers.map(|layer| layer.pictures.len()).sum()
    };
    assert!((1..=3).contains(&pictures(&scene)), "{}", pictures(&scene));

    for step in 1..=60 {
        position.set(f64::from(step) * f64::from(VIEW.0) / 2.0);
        flush(&mut scene);
        let there = pictures(&scene);
        assert!((2..=5).contains(&there), "{there} at step {step}");
    }
}

#[test]
fn images_are_made_from_further_away_than_text() {
    let position = signal(0.0);
    let card = |at: usize| {
        let texels = vec![at as u8; 100 * 100 * 4];
        let pixels = aratu_scene::Image::new(100, 100, texels).expect("four bytes a texel");
        let picture = image(pixels).size(100.0, 100.0);
        row().shrink(0.0).child(picture).child(body("x".into()))
    };
    let cards = (0..60).map(card);
    let mut scene = open(scroll().fill().position(position).children(cards));
    position.set(3_000.0);
    flush(&mut scene);

    let layer = |scene: &Scene| {
        let layers = scene.layers().iter();
        layers.fold([0, 0], |[glyphs, pictures], layer| {
            [glyphs + layer.glyphs.len(), pictures + layer.pictures.len()]
        })
    };
    assert_eq!(
        layer(&scene),
        [10, 16],
        "eight in sight, and one or four past each end"
    );
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-ui time_a_long_page -- --ignored --nocapture"]
fn time_a_long_page() {
    type Page = (&'static str, fn() -> Element);
    let pages: [Page; 3] = [
        ("one text of 100 KB", || {
            scroll()
                .fill()
                .child(body(vec![paragraph(); 210].join("\n")))
        }),
        ("210 paragraphs", || {
            scroll()
                .fill()
                .children((0..210).map(|_| body(paragraph())))
        }),
        ("2,000 labels", || {
            let label = |at: usize| body(format!("Label number {at}")).color(Rgba::BLACK);
            scroll().fill().children((0..2_000).map(label))
        }),
    ];
    for (name, page) in pages {
        open(page());
        let started = Instant::now();
        let mut scene = open(page());
        let mounted = started.elapsed();
        let mut times = Vec::new();
        for _ in 0..600 {
            let started = Instant::now();
            scrolling::scroll_at(&scene, 200.0, 400.0, 0.0, 30.0);
            flush(&mut scene);
            times.push(started.elapsed());
        }
        times.sort();
        println!(
            "{name}: {} glyphs, mounted in {mounted:?}, a frame of scrolling {:?} (p99 {:?})",
            glyphs(&scene),
            times[times.len() / 2],
            times[times.len() * 99 / 100],
        );
    }
}
