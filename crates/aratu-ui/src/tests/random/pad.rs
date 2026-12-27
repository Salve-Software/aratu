//! A canvas that a finger writes on, and what its picture has on the screen.

use std::collections::BTreeMap;

use aratu_scene::{Image, Rect, Rgba, Scene};
use aratu_shell::Pointer;

use super::{Page, Random, flush};
use crate::canvas::{Canvas, Path, Stroke, canvas};
use crate::host::gestures;
use crate::{Element, Gradient, Signal, column, images, signal, text};

const FINGER: Pointer = Pointer::Touch(0);
const ROUNDING: u8 = 1;

pub(super) type Ink = Vec<[f32; 2]>;
pub(super) type Painted = BTreeMap<[i32; 2], [u8; 4]>;

pub(super) fn pad(page: Signal<Page>, ink: Signal<Ink>) -> Element {
    let size = signal([0.0; 2]);
    let told = move || {
        let [width, height] = size.get();
        format!("{width:.1} by {height:.1}")
    };
    let photo = images::blank([3, 2], Rgba::new(200, 120, 0, 140));
    let pad = canvas(move |canvas| ink.with(|ink| draw(canvas, ink, &photo)))
        .height(move || 30.0 + page.get().padding * 3.0)
        .shrink(0.0)
        .measure(size)
        .on_touch(move |touch| ink.update(|ink| ink.push(touch.at)));
    let told = text(told).font_size(8.0);
    column().shrink(0.0).child(pad).child(told)
}

fn draw(canvas: &mut Canvas, ink: &[[f32; 2]], photo: &Image) {
    let [width, height] = canvas.size();
    let level = height * (ink.len() % 7) as f32 / 7.0;
    let fade = Gradient::new([Rgba::rgb(20, 90, 200), Rgba::new(20, 90, 200, 0)]).angle(0.4);
    let bar = Rect::new(width - 21.0, height - level, 17.0, level);
    canvas.fill(&Path::rect(bar), fade);
    let line = Stroke::new(2.5).rounded();
    canvas.stroke(&Path::line(ink.iter().copied()), line, Rgba::BLACK);
    if let Some(end) = ink.last() {
        let dot = Path::circle(*end, 5.0);
        canvas.fade(0.5, |canvas| canvas.fill(&dot, Rgba::rgb(200, 0, 60)));
        canvas.image(photo, Rect::new(end[0] - 30.0, end[1], 13.5, 8.0));
    }
    let [wide, _] = canvas.measure_text(ink.len(), 11.0);
    let green = Rgba::rgb(0, 90, 0);
    canvas.text(ink.len(), [2.0, 12.0], 11.0, green);
    canvas.text("points", [wide + 5.0, 12.0], 9.0, green);
}

pub(super) fn draw_with_finger(scene: &mut Scene, random: &mut Random) -> &'static str {
    let is_pad = |scene: &mut Scene, y: f32| {
        gestures::finger_down(scene, FINGER, [90.0, y], 0.0);
        let is_taken = gestures::is_taken(FINGER);
        if !is_taken {
            gestures::pointer_cancel(0.0);
        }
        is_taken
    };
    let Some(y) = (0..60)
        .map(|at| at as f32 * 7.0)
        .find(|y| is_pad(scene, *y))
    else {
        return "no pad in sight";
    };
    let mut at = [90.0, y];
    for step in 0..random.below(9) {
        let count = 1 + random.below(3);
        let points: Vec<([f32; 2], f64)> = (0..count)
            .map(|_| {
                at = [at[0] + 4.0, at[1] + random.below(9) as f32 - 4.0];
                (at, f64::from(step) * 0.01)
            })
            .collect();
        let seen = random.below(2) == 0;
        let seen = seen.then_some(f64::from(step) * 0.01 + 0.014);
        gestures::finger_traced(FINGER, points.into_iter(), seen);
        flush(scene);
    }
    gestures::finger_up(scene, FINGER, at, 0.2);
    "draw"
}

pub(super) fn painted(scene: &Scene, scale: f32) -> Painted {
    let mut painted = Painted::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement();
        let clip = (place.clip_rect()).unwrap_or(Rect::new(-1e6, -1e6, 2e6, 2e6));
        let is_seen = |[x, y]: [i32; 2]| {
            let [x, y] = [x, y].map(|side| (side as f32 + 0.5) / scale);
            (clip.x..clip.x + clip.w).contains(&x) && (clip.y..clip.y + clip.h).contains(&y)
        };
        for (rect, style) in layer.pictures.rects().iter().zip(layer.pictures.styles()) {
            let image = scene.images.slot(style.image()).map(|(_, image)| image);
            let Some(image) = image.filter(|_| rect.w > 0.0 && place.opacity > 0.0) else {
                continue;
            };
            let corner = [place.offset[0] + rect.x, place.offset[1] + rect.y];
            let [left, top] = corner.map(|side| (side * scale).round() as i32);
            let width = image.width() as usize;
            for (at, texel) in image.pixels().chunks_exact(4).enumerate() {
                let there = [left + (at % width) as i32, top + (at / width) as i32];
                if texel[3] > 0 && is_seen(there) {
                    painted.insert(there, [0, 1, 2, 3].map(|channel| texel[channel]));
                }
            }
        }
    }
    painted
}

pub(super) fn first_difference(here: &Painted, anew: &Painted) -> Option<String> {
    let clear = [0; 4];
    let differs = |at: &&[i32; 2]| {
        let [one, other] = [here, anew].map(|painted| painted.get(*at).unwrap_or(&clear));
        one.iter()
            .zip(other)
            .any(|(one, other)| one.abs_diff(*other) > ROUNDING)
    };
    let at = here.keys().chain(anew.keys()).find(differs)?;
    let (one, other) = (here.get(at), anew.get(at));
    Some(format!("{one:?} at {at:?}, and {other:?} anew"))
}
