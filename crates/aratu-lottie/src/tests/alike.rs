//! Files as apps have them look the same sprite by sprite, on the screen of an app, as painted at once.

use std::sync::Arc;

use aratu_ui::{Headless, Rgba, column, signal};
use aratu_vector::Affine;

use super::timings::FILES;
use crate::model::Movie;
use crate::paint::{Painter, Place};
use crate::stage::{ROOT, Stage};
use crate::{LottieFile, lottie};

const SIDE: f32 = 300.0;

fn over_white(texels: &[u8]) -> Vec<[u8; 3]> {
    let (texels, _) = texels.as_chunks::<4>();
    let mixed = texels.iter().map(|[red, green, blue, alpha]| {
        [red, green, blue].map(|channel| channel.saturating_add(255 - alpha))
    });
    mixed.collect()
}

fn painted_at_once_on_white(movie: &Arc<Movie>, time: f32) -> Vec<[u8; 3]> {
    let (stage, nodes) = Stage::new(Arc::clone(movie), movie.frames, Vec::new());
    let moment = stage.at(time);
    let mut painter = Painter::new(&stage, &moment, &[]);
    let by = SIDE / movie.size[0];
    let map = Affine::scale(by);
    let items = painter.nodes(&nodes, Place { within: ROOT, map });
    let height = (movie.size[1] * by).round();
    let drawing = painter.finish(items, [SIDE, height]);
    let mut texels = over_white(&drawing.paint([SIDE as u32, height as u32]));
    texels.resize((SIDE * SIDE) as usize, [255; 3]);
    texels
}

fn wide_shore_that_goes_by() -> String {
    let ease = r#""o":{"x":[0],"y":[0]},"i":{"x":[1],"y":[1]}"#;
    let fixed = |name: &str, value: &str| format!(r#""{name}":{{"a":0,"k":{value}}}"#);
    let filled = |shape: &str, color: &str| {
        let paint = [fixed("c", color), fixed("o", "100")].join(",");
        format!(r#"{{"ty":"gr","it":[{shape},{{"ty":"fl",{paint}}},{{"ty":"tr"}}]}}"#)
    };
    let block = |place: &str, size: &str| {
        let all = [fixed("p", place), fixed("s", size), fixed("r", "2")].join(",");
        format!(r#"{{"ty":"rc",{all}}}"#)
    };
    let light = |place: &str, sizes: &str| {
        let place = fixed("p", place);
        format!(r#"{{"ty":"el",{place},"s":{{"a":1,"k":[{sizes}]}}}}"#)
    };
    let (growing, flashing) = (
        format!(r#"{{"t":0,"s":[10,10],{ease}}},{{"t":120,"s":[70,40]}}"#),
        r#"{"t":0,"s":[0,0],"h":1},{"t":46,"s":[50,50],"h":1},{"t":48,"s":[0,0],"h":1}"#,
    );
    let mut shapes = vec![
        filled(&light("[60,30]", &growing), "[1,0.8,0]"),
        filled(&light("[120,70]", flashing), "[0.9,0,0.2]"),
    ];
    shapes.extend((0..60).map(|at| {
        let color = ["[0.2,0.4,0.7]", "[0.1,0.6,0.3]"][at % 2];
        filled(&block(&format!("[{},60]", 20 * at + 10), "[14,60]"), color)
    }));
    let sky = filled(&block("[0,0]", "[4000,3000]"), "[0.8,0.9,1]");
    let way = |to: &str| {
        format!(r#""ks":{{"p":{{"a":1,"k":[{{"t":0,"s":[0,0],{ease}}},{{"t":120,"s":{to}}}]}}}}"#)
    };
    let layer = |way: &str, shapes: &str| {
        format!(r#"{{"ty":4,"ip":0,"op":120,{way},"shapes":[{shapes}]}}"#)
    };
    let layers = [
        layer(&way("[-300,0]"), &shapes.join(",")),
        layer(&way("[-30,9]"), &sky),
    ];
    let layers = layers.join(",");
    format!(r#"{{"w":100,"h":80,"fr":60,"ip":0,"op":120,"layers":[{layers}]}}"#)
}

fn mean_and_thousandths_clearly_off(one: &[[u8; 3]], other: &[[u8; 3]]) -> [f32; 2] {
    let pairs = one.iter().zip(other);
    let off = pairs.map(|(one, other)| {
        let channels = one.iter().zip(other);
        channels.map(|(one, other)| u32::from(one.abs_diff(*other)))
    });
    let (mut sum, mut clearly) = (0, 0);
    for channels in off {
        let most = channels.clone().max().unwrap_or_default();
        sum += channels.sum::<u32>();
        clearly += u32::from(most > 90);
    }
    let count = one.len() as f32;
    [sum as f32 / count / 3.0, clearly as f32 / count * 1_000.0]
}

#[test]
fn on_the_screen_it_looks_as_painted_at_once() {
    let shore = wide_shore_that_goes_by();
    let own = [("shore", shore.as_bytes())];
    for (name, bytes) in FILES.into_iter().chain(own) {
        let file = LottieFile::read(bytes).expect("a movie");
        let (movie, part) = (Arc::clone(&file.0), signal(0.0));
        let mut app = Headless::new(SIDE, SIDE, 1.0, move || {
            let animation = lottie(file).progress(part).width(SIDE);
            column().fill().child(animation)
        });
        app.set_background(Rgba::WHITE);
        app.settle();
        for step in 0..8_u8 {
            part.set(f32::from(step) * 0.13);
            app.settle();
            let [first, end] = movie.frames;
            let last = end - 0.01;
            let time = first + (last - first) * f32::from(step) * 0.13;
            let picture = app.picture();
            let shown = over_white(&picture.pixels());
            let [mean, clearly] =
                mean_and_thousandths_clearly_off(&shown, &painted_at_once_on_white(&movie, time));
            println!("{name} at {time:.0}: {mean:.2} off, {clearly:.1} of a thousand clearly");
            assert!(
                mean < 1.5 && clearly < 4.0,
                "{name} at {time}: {mean}, {clearly}"
            );
        }
    }
}
