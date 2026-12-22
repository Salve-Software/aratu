use std::time::{Duration, Instant};

use aratu_scene::{Rect, Scene};

use crate::host::{mounting, placing, scrolling, surroundings};
use crate::{Rgba, Signal, TextAlign, column, list, row, scroll, signal, text};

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
    mounting::mount(
        &mut scene,
        column()
            .fill()
            .padding(10.0)
            .child(text("Hi").font_size(20.0)),
    );
    placing::flush(&mut scene, 200.0, 100.0, 1.0);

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
fn a_label_cut_to_one_line_stays_one_line_tall_in_a_narrow_box() {
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column().fill().child(
            column()
                .width(60.0)
                .child(text("a sentence too long for its box").max_lines(1)),
        ),
    );
    placing::flush(&mut scene, 200.0, 100.0, 1.0);

    let glyphs = changed_glyph_rects(&mut scene);

    assert!(glyphs.len() < 26, "cut short: {} glyphs", glyphs.len());
    let bottom = glyphs
        .iter()
        .map(|glyph| glyph.y + glyph.h)
        .fold(0.0, f32::max);
    let right = glyphs
        .iter()
        .map(|glyph| glyph.x + glyph.w)
        .fold(0.0, f32::max);
    assert!(bottom <= 20.0, "one line of 20 points: {bottom}");
    assert!(right <= 61.0, "inside the box: {right}");
}

#[test]
fn a_label_in_an_item_that_shrinks_wraps_inside_its_share_of_the_row() {
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column().fill().child(
            row()
                .width(200.0)
                .gap(10.0)
                .child(row().size(50.0, 50.0))
                .child(
                    column()
                        .grow(1.0)
                        .shrink(1.0)
                        .child(text("words that do not fit in one line of this row")),
                ),
        ),
    );
    placing::flush(&mut scene, 400.0, 400.0, 1.0);

    let glyphs = changed_glyph_rects(&mut scene);
    let right = glyphs
        .iter()
        .map(|glyph| glyph.x + glyph.w)
        .fold(0.0, f32::max);
    let bottom = glyphs
        .iter()
        .map(|glyph| glyph.y + glyph.h)
        .fold(0.0, f32::max);

    assert!(
        glyphs.iter().all(|glyph| glyph.x >= 60.0),
        "right of the square"
    );
    assert!(right <= 201.0, "inside the row: {right}");
    assert!(bottom > 20.0, "more than one line: {bottom}");
}

#[test]
fn a_label_with_padding_draws_inside_it() {
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column().fill().child(
            text("Hi there")
                .padding(10.0)
                .width(60.0)
                .background(Rgba::WHITE),
        ),
    );
    placing::flush(&mut scene, 200.0, 200.0, 1.0);

    let glyphs = changed_glyph_rects(&mut scene);
    let left = glyphs.iter().map(|glyph| glyph.x).fold(f32::MAX, f32::min);
    let top = glyphs.iter().map(|glyph| glyph.y).fold(f32::MAX, f32::min);
    let right = glyphs
        .iter()
        .map(|glyph| glyph.x + glyph.w)
        .fold(0.0, f32::max);

    assert!(
        left >= 10.0 && top >= 10.0,
        "inside the padding: {left}, {top}"
    );
    assert!(right <= 50.5, "wrapped inside the padding: {right}");
}

#[test]
fn a_label_with_padding_is_as_tall_as_one_in_a_box_with_it() {
    let words = "the tide comes in and the crabs climb the roots";
    let marks = |width: f32, padded: crate::Element| {
        let mut scene = Scene::new();
        let mark = row().size(10.0, 10.0).background(Rgba::BLACK);
        let page = column().width(width).child(padded).child(mark);
        mounting::mount(&mut scene, column().fill().child(page));
        placing::flush(&mut scene, 400.0, 800.0, 1.0);
        let glyphs = changed_glyph_rects(&mut scene);
        (glyphs, scene.layers()[0].quads.rects().to_vec())
    };
    for width in 120..300 {
        let width = width as f32;
        let padded = marks(width, text(words).padding(30.0));
        let boxed = marks(width, column().padding(30.0).child(text(words)));
        assert_eq!(padded, boxed, "{width} points wide");
    }
}

#[test]
fn a_bold_label_is_wider_than_a_regular_one() {
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column()
            .fill()
            .child(text("Crab"))
            .child(text("Crab").bold()),
    );
    placing::flush(&mut scene, 200.0, 100.0, 1.0);

    let glyphs = changed_glyph_rects(&mut scene);
    let (regular, bold) = glyphs.split_at(4);
    let width = |glyphs: &[Rect]| glyphs[3].x + glyphs[3].w - glyphs[0].x;

    assert!(width(bold) > width(regular), "{bold:?} against {regular:?}");
}

#[test]
#[cfg(target_os = "macos")]
fn a_label_is_set_in_its_font_or_in_that_of_the_app() {
    use crate::FontFamily;

    let menlo = std::fs::read("/System/Library/Fonts/Menlo.ttc").expect("a font of macOS");
    let files = Box::leak(Box::new([&*Box::leak(menlo.into_boxed_slice())]));
    let menlo: &FontFamily = Box::leak(Box::new(FontFamily::new(files)));
    let steps = |of_app: Option<&'static FontFamily>, label: crate::Element| {
        mounting::reset();
        surroundings::set_font(of_app);
        let mut scene = Scene::new();
        mounting::mount(&mut scene, column().fill().child(label.font_size(20.0)));
        placing::flush(&mut scene, 400.0, 100.0, 1.0);
        let glyphs = changed_glyph_rects(&mut scene);
        [0, 1].map(|line| glyphs[2 * line + 1].x - glyphs[2 * line].x)
    };
    let words = "ll\nmm";
    let [narrow, wide] = steps(None, text(words));
    assert!(wide > narrow + 4.0, "{narrow} and {wide}");
    for (of_app, label) in [(None, text(words).font(menlo)), (Some(menlo), text(words))] {
        let [narrow, wide] = steps(of_app, label);
        assert!((narrow - wide).abs() <= 1.0, "{narrow} and {wide}");
    }
    mounting::reset();
}

#[test]
fn letters_spaced_apart_leave_room_that_grows_with_the_text() {
    let lefts = |spacing: f32, scale: f32| {
        surroundings::set_text_scale(scale);
        let mut scene = Scene::new();
        let label = text("nnn").font_size(20.0).letter_spacing(spacing);
        mounting::mount(&mut scene, column().fill().child(label));
        placing::flush(&mut scene, 200.0, 100.0, 1.0);
        surroundings::set_text_scale(1.0);
        changed_glyph_rects(&mut scene)
            .iter()
            .map(|rect| rect.x)
            .collect::<Vec<_>>()
    };
    let apart = |scale: f32| {
        let (plain, spaced) = (lefts(0.0, scale), lefts(4.0, scale));
        spaced[2] - plain[2]
    };
    assert!((apart(1.0) - 8.0).abs() <= 1.0, "{}", apart(1.0));
    assert!((apart(1.5) - 12.0).abs() <= 1.0, "{}", apart(1.5));
}

#[test]
fn centered_text_sits_in_the_middle_of_a_wider_box() {
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column()
            .fill()
            .child(text("Hi").width(100.0).text_align(TextAlign::Center)),
    );
    placing::flush(&mut scene, 200.0, 100.0, 1.0);

    let glyphs = changed_glyph_rects(&mut scene);
    let left = glyphs[0].x;
    let right = glyphs[1].x + glyphs[1].w;

    assert!((left - (100.0 - right)).abs() <= 2.0, "{left} and {right}");
}

/// The glyphs of a label in a box, after its text or the box's width changed to what they are now.
fn glyphs_after(from: (&str, f32), to: (&str, f32), align: TextAlign) -> Vec<Rect> {
    let (content, width) = (signal(from.0.to_owned()), signal(from.1));
    let label = text(move || content.get()).text_align(align);
    let label = label.width(move || width.get());
    let mut scene = Scene::new();
    mounting::mount(&mut scene, column().fill().child(label));
    placing::flush(&mut scene, 400.0, 100.0, 1.0);
    content.set(to.0.to_owned());
    width.set(to.1);
    placing::flush(&mut scene, 400.0, 100.0, 1.0);
    let rects = scene.layers()[0].glyphs.rects().iter();
    rects.copied().filter(|rect| rect.w > 0.0).collect()
}

#[test]
fn a_label_that_changed_looks_as_if_it_had_always_been_so() {
    let labels = [
        ("crab", 200.0),
        ("a crab", 200.0),
        ("crab", 260.0),
        ("שלום", 200.0),
    ];
    let others = [
        ("mud", 200.0),
        ("crab", 320.0),
        ("עולם שם", 200.0),
        ("שלום", 260.0),
    ];
    for align in [TextAlign::Start, TextAlign::Center, TextAlign::End] {
        for (from, to) in labels.into_iter().zip(others) {
            let changed = glyphs_after(from, to, align);
            let anew = glyphs_after(to, to, align);
            assert_eq!(changed, anew, "{from:?} to {to:?}, {align:?}");
            for (from, to) in [(from, (to.0, from.1)), (from, (from.0, to.1))] {
                let changed = glyphs_after(from, to, align);
                assert_eq!(changed, glyphs_after(to, to, align), "{from:?} to {to:?}");
            }
        }
    }
}

#[test]
fn reactive_text_is_reshaped_when_its_signal_changes() {
    let count = signal(7);
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column().fill().child(text(move || count.get().to_string())),
    );
    placing::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(scene.layers()[0].glyphs.len(), 1);

    count.set(128);
    placing::flush(&mut scene, 200.0, 100.0, 1.0);

    assert_eq!(scene.layers()[0].glyphs.len(), 3);
}

#[test]
fn a_label_that_only_moves_keeps_its_glyphs_and_rasterizes_nothing() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, column().fill().center().child(text("Hi")));
    placing::flush(&mut scene, 200.0, 100.0, 1.0);
    let before = changed_glyph_rects(&mut scene);
    scene.atlas.take_dirty();

    placing::flush(&mut scene, 200.0, 200.0, 1.0);
    let after = changed_glyph_rects(&mut scene);

    assert_eq!(after.len(), before.len());
    assert_eq!(after[0].y - before[0].y, 50.0, "half of the extra height");
    assert_eq!(after[0].x, before[0].x);
    assert_eq!(scene.layers()[0].glyphs.slots(), 2, "the same two slots");
    assert!(!scene.atlas.is_dirty());
}

#[test]
fn a_screen_of_many_sizes_draws_every_letter_on_a_dense_display() {
    let letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let size = signal(0_u8);
    let mut scene = Scene::new();
    let mut screen = column().fill();
    for at in 0..12_u8 {
        let label = text(letters).font_size(12.0 + 2.0 * f32::from(at));
        screen = screen.child(label.max_lines(1));
    }
    let counted = move || format!("{letters}{}", size.get());
    mounting::mount(&mut scene, screen.child(text(counted).font_size(40.0)));
    placing::flush(&mut scene, 4000.0, 2000.0, 3.0);

    assert_eq!(scene.layers()[0].glyphs.len(), 13 * letters.len() + 1);
    let (width, height) = scene.atlas.size();
    assert!(width * height > 1024 * 1024, "{width} by {height}");

    size.set(7);
    placing::flush(&mut scene, 4000.0, 2000.0, 3.0);
    assert_eq!(scene.layers()[0].glyphs.len(), 13 * letters.len() + 1);
}

#[test]
fn a_reactive_text_color_repaints_the_glyphs_without_layout() {
    const WARM: Rgba = Rgba::rgb(255, 0, 0);
    let warm = signal(false);
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column().fill().child(text("Hi").color(
            move || {
                if warm.get() { WARM } else { Rgba::BLACK }
            },
        )),
    );
    placing::flush(&mut scene, 200.0, 100.0, 1.0);
    let glyphs = &mut scene.layers_mut()[0].glyphs;
    glyphs.flush_rects(|_, _| {});
    glyphs.flush_styles(|_, _| {});

    warm.set(true);
    let placed = placing::flush(&mut scene, 200.0, 100.0, 1.0);

    assert_eq!(placed, 0, "a color needs no layout");
    let glyphs = &mut scene.layers_mut()[0].glyphs;
    let mut colors = Vec::new();
    glyphs.flush_styles(|_, styles| colors.extend(styles.iter().map(|style| style.color)));
    assert_eq!(colors, [WARM, WARM]);
    let mut moved = 0;
    glyphs.flush_rects(|_, rects| moved += rects.len());
    assert_eq!(moved, 0);
}

#[test]
fn a_hidden_element_leaves_the_layout_and_the_screen() {
    let hidden = signal(false);
    let mut scene = Scene::new();
    let fill_at = |scene: &Scene, x: f32, y: f32| {
        let hit = scene.hit_test(x, y).expect("a quad under the point");
        scene[hit.layer].quads.style(hit.quad).unwrap().fill
    };
    mounting::mount(
        &mut scene,
        column()
            .fill()
            .child(
                column()
                    .hidden(move || hidden.get())
                    .child(row().size(20.0, 20.0).background(Rgba::BLACK))
                    .child(text("Hi")),
            )
            .child(row().size(20.0, 20.0).background(Rgba::WHITE)),
    );
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(fill_at(&scene, 5.0, 5.0), Rgba::BLACK);
    assert_eq!(scene.layers()[0].glyphs.len(), 2);

    hidden.set(true);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        fill_at(&scene, 5.0, 5.0),
        Rgba::WHITE,
        "what follows moves up"
    );
    assert_eq!(scene.layers()[0].glyphs.len(), 0);

    hidden.set(false);
    placing::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(fill_at(&scene, 5.0, 5.0), Rgba::BLACK);
    assert_eq!(scene.layers()[0].glyphs.len(), 2);
}

#[test]
fn a_text_change_revisits_only_the_path_down_to_its_label() {
    let count = signal(1);
    let mut scene = Scene::new();
    let tiles = (0..500).map(|_| row().size(10.0, 10.0).background(Rgba::BLACK));
    mounting::mount(
        &mut scene,
        column()
            .fill()
            .child(row().child(text(move || count.get().to_string())))
            .child(row().wrap().children(tiles)),
    );
    let mounted = placing::flush(&mut scene, 400.0, 400.0, 1.0);
    assert_eq!(mounted, 504, "the first pass places every node");

    count.set(2);
    let placed = placing::flush(&mut scene, 400.0, 400.0, 1.0);

    assert_eq!(placed, 3, "the root, the row and the label");
}

#[test]
fn a_text_change_rewrites_only_the_glyphs_that_differ() {
    let last = signal(1);
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column()
            .fill()
            .child(text(move || format!("{}{}", "a".repeat(70), last.get()))),
    );
    placing::flush(&mut scene, 2000.0, 100.0, 1.0);
    let glyphs = &mut scene.layers_mut()[0].glyphs;
    assert_eq!(glyphs.len(), 71);
    glyphs.flush_rects(|_, _| {});
    glyphs.flush_styles(|_, _| {});

    last.set(2);
    placing::flush(&mut scene, 2000.0, 100.0, 1.0);

    let glyphs = &mut scene.layers_mut()[0].glyphs;
    let mut rewritten = 0;
    glyphs.flush_styles(|_, styles| rewritten += styles.len());
    assert_eq!(rewritten, 7, "only the page that holds the last glyph");
    assert_eq!(glyphs.slots(), 71, "the same slots");
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-ui time_ -- --ignored --nocapture"]
fn time_a_label_change() {
    use std::time::{Duration, Instant};

    let count = signal(0_u32);
    let mut scene = Scene::new();
    mounting::mount(
        &mut scene,
        column().fill().child(
            column()
                .child(text("Aratu").font_size(22.0))
                .child(text(move || format!("{} of 180 lit", count.get())).font_size(14.0)),
        ),
    );
    placing::flush(&mut scene, 432.0, 900.0, 2.0);

    let rounds = 5000;
    let (mut write, mut flush) = (Duration::ZERO, Duration::ZERO);
    for round in 1..=rounds {
        let start = Instant::now();
        count.set(round * 7 % 180);
        let written = Instant::now();
        placing::flush(&mut scene, 432.0, 900.0, 2.0);
        write += written - start;
        flush += written.elapsed();
    }
    println!("write {:?}, flush {:?}", write / rounds, flush / rounds);
}

/// What the usual operations on a keyed list of rows with text cost, one each.
#[test]
#[ignore = "prints timings; run with --release --ignored --nocapture"]
fn time_keyed_rows() {
    use std::time::Instant;

    let items = signal(Vec::<u32>::new());
    let mut scene = Scene::new();
    let rows = scroll().fill().each(
        move || items.get(),
        |item| *item,
        |item| {
            row()
                .height(24.0)
                .child(text(format!("{item}")).font_size(14.0))
                .child(text("a row of the list").font_size(14.0))
        },
    );
    mounting::mount(&mut scene, rows);
    placing::flush(&mut scene, 432.0, 900.0, 2.0);

    let mut step = |name: &str, list: Vec<u32>| {
        let start = Instant::now();
        items.set(list);
        placing::flush(&mut scene, 432.0, 900.0, 2.0);
        println!("{name}: {:?}", start.elapsed());
    };
    let first: Vec<u32> = (0..1_000).collect();
    step("create 1,000", first.clone());
    step("append 1,000", (0..2_000).collect());
    step("remove 1,000", first.clone());
    let mut swapped = first.clone();
    swapped.swap(1, 998);
    step("swap 2 of 1,000", swapped);
    let mut without = first.clone();
    without.remove(500);
    step("remove 1 of 1,000", without);
    step("replace 1,000", (5_000..6_000).collect());
    step("clear", Vec::new());
}

/// What a frame of scrolling a list costs the UI, with and without a row to recycle.
#[test]
#[ignore = "prints timings; run with --release --ignored --nocapture"]
fn time_list_scrolling() {
    use std::time::{Duration, Instant};

    let mut scene = Scene::new();
    let rows = list(100_000, 64.0, |index| {
        row()
            .padding(12.0)
            .gap(12.0)
            .background(Rgba::BLACK)
            .child(row().size(40.0, 40.0).background(Rgba::WHITE))
            .child(
                column()
                    .child(text(move || format!("Row {}", index.get() + 1)).font_size(16.0))
                    .child(text("Moves with one offset").font_size(13.0)),
            )
    });
    mounting::mount(&mut scene, rows.fill().gap(8.0));
    placing::flush(&mut scene, 432.0, 900.0, 2.0);

    let rounds = 2_000;
    for (name, by) in [("12 points", 12.0), ("72 points, a row each", 72.0)] {
        let mut spent = Duration::ZERO;
        for _ in 0..rounds {
            let start = Instant::now();
            scrolling::scroll_at(&scene, 200.0, 400.0, 0.0, by);
            placing::flush(&mut scene, 432.0, 900.0, 2.0);
            spent += start.elapsed();
        }
        println!("{name}: {:?} a frame", spent / rounds);
    }
}

#[test]
fn a_new_key_replaces_a_wrapped_label_with_reactive_text() {
    let mut scene = Scene::new();
    let keys = signal(vec![0]);
    let name = signal(String::from("Hi"));
    let root = column().fill().each(
        move || keys.get(),
        |key| *key,
        move |key| {
            if key == 0 {
                text("many old words").width(40.0).font_size(12.0)
            } else {
                text(move || name.get())
                    .font_size(24.0)
                    .color(Rgba::rgb(255, 0, 0))
            }
        },
    );
    mounting::mount(&mut scene, root);
    placing::flush(&mut scene, 200.0, 200.0, 1.0);
    keys.set(vec![1]);
    placing::flush(&mut scene, 200.0, 200.0, 1.0);

    let live = |scene: &Scene| {
        scene
            .layers()
            .iter()
            .map(|layer| layer.glyphs.len())
            .sum::<usize>()
    };
    assert_eq!(live(&scene), 2, "only the new text remains");
    name.set(String::new());
    placing::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(live(&scene), 0, "the replacement follows its own signal");
    name.set(String::from("A"));
    placing::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(live(&scene), 1);
    let mut colors = Vec::new();
    for layer in scene.layers_mut() {
        layer
            .glyphs
            .flush_styles(|_, styles| colors.push(styles[0].color));
    }
    assert_eq!(colors, [Rgba::rgb(255, 0, 0)]);
}

fn create_and_clear_rows(label: fn(u32) -> String) -> f64 {
    use std::time::Instant;

    let items = signal(Vec::<u32>::new());
    let mut scene = Scene::new();
    let rows = scroll().fill().each(
        move || items.get(),
        |item| *item,
        move |item| {
            row()
                .height(24.0)
                .child(text(format!("{item}")).font_size(14.0))
                .child(text(label(item)).font_size(14.0))
        },
    );
    mounting::mount(&mut scene, rows);
    placing::flush(&mut scene, 432.0, 900.0, 2.0);
    let mut rounds = Vec::new();
    for round in 0..150_u32 {
        let first = round * 1_000;
        let start = Instant::now();
        items.set((first..first + 1_000).collect());
        placing::flush(&mut scene, 432.0, 900.0, 2.0);
        items.set(Vec::new());
        placing::flush(&mut scene, 432.0, 900.0, 2.0);
        rounds.push(start.elapsed().as_secs_f64() * 1e3);
    }
    rounds.sort_by(f64::total_cmp);
    rounds[rounds.len() / 2]
}

#[test]
#[ignore = "reports a timing for bench/text.py"]
fn measure_repeated_row_text() {
    let median = create_and_clear_rows(|_| String::from("a row of the list"));
    println!("\n{{\"create_clear_ms\":{median:.3}}}");
}

#[test]
#[ignore = "reports a timing for bench/text.py"]
fn measure_unique_row_text() {
    let median = create_and_clear_rows(|item| format!("w{item} q{item} z{item}"));
    println!("\n{{\"create_clear_ms\":{median:.3}}}");
}

#[cfg(target_vendor = "apple")]
#[test]
fn an_emoji_in_a_label_is_a_picture_beside_its_glyphs() {
    let mut scene = Scene::new();
    let content = signal(String::from("Hi 🎉"));
    let root = column()
        .fill()
        .padding(10.0)
        .child(text(move || content.get()).font_size(16.0));
    crate::mount(&mut scene, root, 300.0, 100.0, 2.0);
    let layer = scene.order()[0];
    assert_eq!(scene[layer].glyphs.len(), 2);
    assert_eq!(scene[layer].pictures.len(), 1);
    assert_eq!(scene.images.len(), 1);
    let party = scene[layer].pictures.rects()[0];
    assert!(
        party.x > 10.0 && party.y >= 10.0,
        "after the text, inside the padding"
    );
    assert_eq!([party.w, party.h], [20.0, 20.0]);

    content.set(String::from("🎉🎉 and 🌊"));
    placing::flush(&mut scene, 300.0, 100.0, 2.0);
    assert_eq!(scene[layer].pictures.len(), 3);
    assert_eq!(
        scene.images.len(),
        2,
        "one image per emoji, kept for the next label"
    );

    content.set(String::from("plain"));
    placing::flush(&mut scene, 300.0, 100.0, 2.0);
    assert_eq!(scene[layer].pictures.len(), 0);
}

/// Each glyph shown, by where it is, with how many pixels of the atlas it takes.
fn glyph_sizes(scene: &Scene) -> Vec<(Rect, [u16; 2])> {
    let mut shown = Vec::new();
    for layer in scene.order() {
        let store = &scene[*layer].glyphs;
        for (rect, style) in store.rects().iter().zip(store.styles()) {
            if rect.w > 0.0 {
                shown.push((*rect, [style.atlas[2], style.atlas[3]]));
            }
        }
    }
    shown.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    shown
}

/// Flushes after the element came to rest until its glyphs were drawn anew, for five seconds.
fn drawn_anew(scene: &mut Scene, before: &[(Rect, [u16; 2])]) -> Vec<(Rect, [u16; 2])> {
    placing::flush(scene, 200.0, 400.0, 2.0);
    std::thread::sleep(Duration::from_millis(150));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        placing::flush(scene, 200.0, 400.0, 2.0);
        let now = glyph_sizes(scene);
        if now != before || Instant::now() > deadline {
            return now;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn grown_text(size: f32) -> (Scene, Signal<f32>) {
    let mut scene = Scene::new();
    let grown = signal(1.0_f32);
    let label = column()
        .child(text("Hi").font_size(size))
        .scale(move || grown.get());
    crate::mount(&mut scene, column().fill().child(label), 200.0, 400.0, 2.0);
    (scene, grown)
}

#[test]
fn a_text_that_came_to_rest_grown_is_drawn_as_fine_as_it_shows() {
    let (mut scene, grown) = grown_text(20.0);
    let before = glyph_sizes(&scene);
    assert_eq!(before.len(), 2);

    grown.set(2.0);
    let after = drawn_anew(&mut scene, &before);

    assert_eq!(after.len(), 2);
    for ((was, [w, h]), (now, [wide, tall])) in before.iter().zip(&after) {
        assert!(
            (now.x - was.x).abs() <= 0.5 && (now.w - was.w).abs() <= 0.5,
            "{was:?} {now:?}"
        );
        let ratio = f32::from(*tall) / f32::from(*h);
        assert!((1.8..=2.2).contains(&ratio), "twice as tall: {h} to {tall}");
        assert!(*wide > *w, "wider in the atlas: {w} to {wide}");
    }

    grown.set(1.0);
    let back = drawn_anew(&mut scene, &after);
    assert_eq!(back, before, "as it was once at its own size");
}

#[test]
fn a_large_text_grown_far_is_drawn_no_finer_than_the_atlas_holds() {
    let (mut scene, grown) = grown_text(100.0);
    let before = glyph_sizes(&scene);

    grown.set(4.0);
    let after = drawn_anew(&mut scene, &before);

    let [(_, [_, h]), ..] = before[..] else {
        panic!("no glyph: {before:?}");
    };
    let [(_, [_, tall]), ..] = after[..] else {
        panic!("no glyph: {after:?}");
    };
    let ratio = f32::from(tall) / f32::from(h);
    assert!(
        (1.1..1.4).contains(&ratio),
        "256 pixels to the em of 200: {h} to {tall}"
    );
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-ui time_ -- --ignored --nocapture"]
fn time_drawing_a_grown_screen_of_text_anew() {
    const PROSE: &str = "Words of a message as long as a line of a phone, and a few more";
    let grown = signal(1.0_f32);
    let mut lines = column();
    for line in 0..40 {
        lines = lines.child(text(format!("{line} {PROSE}")).font_size(17.0));
    }
    let mut scene = Scene::new();
    let page = lines.scale(move || grown.get());
    crate::mount(&mut scene, column().fill().child(page), 390.0, 844.0, 3.0);
    for by in [2.0_f32, 4.0] {
        let mut times = Vec::new();
        for round in 0..10 {
            for set in [by, 1.0] {
                grown.set(set);
                placing::flush(&mut scene, 390.0, 844.0, 3.0);
                std::thread::sleep(Duration::from_millis(150));
                let before = glyph_sizes(&scene);
                let start = Instant::now();
                placing::flush(&mut scene, 390.0, 844.0, 3.0);
                let took = start.elapsed().as_secs_f64() * 1e3;
                assert_ne!(glyph_sizes(&scene), before, "drawn anew in round {round}");
                if set == by {
                    times.push(took);
                }
            }
        }
        let first = times[0];
        times.sort_by(f64::total_cmp);
        println!("grown {by}: first {first:.2} ms, median {:.2} ms", times[5]);
    }
}
