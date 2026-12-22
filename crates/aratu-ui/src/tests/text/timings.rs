use std::time::{Duration, Instant};

use aratu_scene::Scene;

use super::glyph_sizes;
use crate::host::{mounting, placing, scrolling};
use crate::{Rgba, column, list, row, scroll, signal, text};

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
