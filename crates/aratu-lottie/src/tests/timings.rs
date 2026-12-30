//! What it costs to read a file, to paint its sprites and to show a frame, for files as apps have them.

use std::collections::HashMap;
use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use aratu_ui::{Element, Headless, Image, row};
use aratu_vector::{Affine, Painted, Rasterizer};

use crate::paint::Painter;
use crate::parts::Parts;
use crate::pictures::{Look, Shown};
use crate::read::read;
use crate::{LottieFile, lottie};

pub(super) const FILES: [(&str, &[u8]); 4] = [
    ("check", include_bytes!("files/check.json")),
    ("ring", include_bytes!("files/ring.json")),
    ("boat", include_bytes!("files/boat.json")),
    ("harbor", include_bytes!("files/harbor.json")),
];
const ROUNDS: usize = 21;
const DENSITY: f32 = 3.0;
const FRAME: f64 = 1.0 / 120.0;
const FRAMES: u32 = 480;

fn middle(mut run: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..ROUNDS)
        .map(|_| {
            let began = Instant::now();
            run();
            began.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times[ROUNDS / 2]
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-lottie time_ -- --ignored --nocapture"]
fn time_reading_and_painting() {
    for (name, file) in FILES {
        let reads = middle(|| drop(black_box(read(file))));
        let movie = Arc::new(read(file).expect("a movie"));
        assert!(movie.not_drawn.is_empty(), "{:?}", movie.not_drawn);
        let take_apart = || Parts::new(Arc::clone(&movie), movie.frames, Vec::new());
        let parts_take = middle(|| drop(black_box(take_apart())));
        let parts = take_apart();
        let look = Look {
            points_of_a_unit: [1.0; 2],
            density: DENSITY,
            colors: Vec::new(),
        };
        let place = std::convert::identity::<Image>;
        let paints = middle(|| drop(black_box(look.clone().paint_sprites(&parts, place))));
        let still = middle(|| drop(black_box(look.clone().paint_moment(&parts, 20.0, place))));
        let Shown::Sprites(all) = look.paint_sprites(&parts, place).shown else {
            panic!("the sprites");
        };
        let images = all.iter().filter_map(|picture| picture.image.as_ref());
        let images = images.map(|image| (image.address(), image.byte_len()));
        let images: HashMap<_, _> = images.collect();
        let bytes: usize = images.values().sum();
        let changing = parts.sprites.iter().filter(|own| !own.is_still).count();
        println!(
            "{name}: {} bytes; read {reads:.0} µs, taken apart {parts_take:.0} µs; {} sprites, of \
             which {changing} change; painted {paints:.0} µs into {} pictures of {} KB, one moment \
             {still:.0} µs",
            file.len(),
            all.len(),
            images.len(),
            bytes >> 10,
        );
    }
}

struct MicrosOf {
    drawn_frames: Vec<f64>,
    handing_over: Option<f64>,
}

fn micros_of(run: impl FnOnce()) -> f64 {
    let began = Instant::now();
    run();
    began.elapsed().as_secs_f64() * 1e6
}

fn costs_of(root: impl Fn() -> Element + Clone + 'static) -> MicrosOf {
    let open = || {
        let mut app = Headless::new(400.0, 400.0, DENSITY, root.clone());
        app.settle();
        app
    };
    let mut handed_over = Vec::new();
    let mut app = open();
    let is_drawn: Vec<bool> = (0..FRAMES)
        .map(|_| {
            let mut is_awake = false;
            let asked = micros_of(|| is_awake = app.needs_frames());
            if !is_awake {
                handed_over.push(asked);
            }
            app.advance(FRAME);
            is_awake
        })
        .collect();
    drop(app);
    let mut app = open();
    let each = is_drawn.iter().map(|_| micros_of(|| app.advance(FRAME)));
    let each: Vec<f64> = each.collect();
    let drawn = each
        .iter()
        .zip(&is_drawn)
        .filter(|(_, is_drawn)| **is_drawn);
    let mut drawn: Vec<f64> = drawn.map(|(took, _)| *took).collect();
    drawn.sort_by(f64::total_cmp);
    handed_over.sort_by(f64::total_cmp);
    MicrosOf {
        handing_over: handed_over.get(handed_over.len() / 2).copied(),
        drawn_frames: drawn,
    }
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-lottie time_ -- --ignored --nocapture"]
fn time_a_frame() {
    for (name, file) in FILES {
        let file = LottieFile::read(file).expect("a movie");
        let show = move || row().child(lottie(file.clone()).width(300.0).looping());
        let MicrosOf {
            drawn_frames,
            handing_over,
        } = costs_of(show);
        let count = drawn_frames.len();
        let mean = drawn_frames.iter().sum::<f64>() / count.max(1) as f64;
        let most = drawn_frames.last().copied().unwrap_or_default();
        println!(
            "{name}: the app draws {count} of {FRAMES} frames, each in {mean:.0} µs, {most:.0} at most; \
             it hands the others over in {:.0} µs",
            handing_over.unwrap_or_default()
        );
    }
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-lottie time_ -- --ignored --nocapture"]
fn time_a_single_canvas() {
    for (name, file) in FILES {
        let movie = Arc::new(read(file).expect("a movie"));
        let parts = Parts::new(Arc::clone(&movie), movie.frames, Vec::new());
        let drawing_at = |time: f32| {
            let moment = parts.stage.at(time);
            let mut painter = Painter::new(&parts.stage, &moment, &[]);
            let items = painter.all(&parts.sprites, Affine::default());
            painter.finish(items, movie.size)
        };
        let mut rasterizer = Rasterizer::default();
        let mut before = drawing_at(0.0);
        let mut painted = Painted::new(&before, DENSITY, &mut rasterizer);
        let mut time = 0.0;
        let frame = middle(|| {
            time += 0.5;
            let now = drawing_at(time);
            painted = painted
                .take()
                .and_then(|painted| painted.update(&before, &now, &mut rasterizer));
            before = now;
        });
        println!("{name}: {frame:.0} µs for a frame that is drawn on one canvas");
    }
}
