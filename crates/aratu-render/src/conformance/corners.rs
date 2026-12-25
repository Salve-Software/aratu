//! Boxes and pictures with a radius for each corner, against those with the same for all.

use std::ops::Range;

use aratu_scene::{QuadStyle, Radii, Rect, Rgba, Scene};

use super::pictures::{insert_image, whole};
use super::{BLUE, GREEN, RED, SMOOTH_SLACK, Screenshot, TestBackend, WHITE};

const SIDE: u32 = 128;
const SCALE: f32 = 2.0;
const BOX: Rect = Rect::new(8.0, 6.0, 48.0, 52.0);
const CENTER: [u32; 2] = [64, 64];
const RADII: [f32; 4] = [5.0, 14.0, 9.5, 0.0];

// Core Animation antialiases outlines in 16 levels, and apart from what is under them, so there a
// pixel may be as any of those around it.
pub(super) fn is_alike<S: TestBackend>(
    Rgba(color): Rgba,
    (x, y): (u32, u32),
    other: impl Fn(u32, u32) -> Rgba,
    side: u32,
) -> bool {
    let around = u32::from(!S::COUNTS_UPLOADS);
    let near = |at: u32| at.saturating_sub(around)..=(at + around).min(side - 1);
    let colors = near(y).flat_map(|y| near(x).map(move |x| (x, y)));
    let colors: Vec<_> = colors.map(|(x, y)| other(x, y).0).collect();
    (0..4).all(|channel| {
        let levels = || colors.iter().map(|color| color[channel]);
        let low = levels().min().unwrap_or(0).saturating_sub(SMOOTH_SLACK);
        let high = levels().max().unwrap_or(0).saturating_add(SMOOTH_SLACK);
        (low..=high).contains(&color[channel])
    })
}

fn quarters() -> [[Range<u32>; 2]; 4] {
    let [x, y] = CENTER;
    let [left, right] = [0..x, x..SIDE];
    let [upper, lower] = [0..y, y..SIDE];
    [
        [left.clone(), upper.clone()],
        [right.clone(), upper],
        [left, lower.clone()],
        [right, lower],
    ]
}

fn expect_alike<S: TestBackend>(
    [across, down]: [Range<u32>; 2],
    one: &Screenshot,
    other: impl Fn(u32, u32) -> Rgba,
    what: &str,
) {
    for (x, y) in down.flat_map(|y| across.clone().map(move |x| (x, y))) {
        let color = one.at(x, y);
        assert!(
            is_alike::<S>(color, (x, y), &other, SIDE),
            "{what}, ({x}, {y}): {color:?} for {:?}",
            other(x, y)
        );
    }
}

fn shown<S: TestBackend>(fill: impl FnOnce(&mut Scene)) -> Option<Screenshot> {
    let mut stage = S::open(SIDE, SIDE, SCALE)?;
    let mut scene = Scene::new();
    fill(&mut scene);
    stage.sync(&mut scene);
    Some(stage.screenshot(WHITE))
}

fn a_box<S: TestBackend>(rect: Rect, style: QuadStyle) -> Option<Screenshot> {
    shown::<S>(|scene| {
        let layer = scene.push_layer();
        scene[layer].quads.insert(rect, style);
    })
}

pub fn each_corner_of_a_box_looks_as_if_all_had_its_radius<S: TestBackend>() {
    let kinds = [
        QuadStyle::fill(RED),
        QuadStyle::fill(RED).border(3.0, BLUE),
        QuadStyle::fill(RED).border(2.0, Rgba::new(0, 0, 255, 90)),
        QuadStyle::gradient(RED, GREEN, 0.8),
        QuadStyle::shadow(BLUE, 2.0),
    ];
    for style in kinds {
        let Some(mixed) = a_box::<S>(BOX, style.with_radii(Radii::each(RADII))) else {
            return;
        };
        for (quarter, radius) in quarters().into_iter().zip(RADII) {
            let Some(alike) = a_box::<S>(BOX, style.radius(radius)) else {
                return;
            };
            let what = format!("{style:?}, a radius of {radius}");
            expect_alike::<S>(quarter, &mixed, |x, y| alike.at(x, y), &what);
        }
    }
}

pub fn a_corner_as_large_as_its_box_is_a_quarter_of_a_circle<S: TestBackend>() {
    let rect = Rect::new(4.0, 4.0, 40.0, 40.0);
    let style = QuadStyle::fill(BLUE);
    let quarter = style.with_radii(Radii::each([40.0, 0.0, 0.0, 0.0]));
    let leaf = style.with_radii(Radii::each([40.0, 0.0, 0.0, 40.0]));
    let circle = |x, y| a_box::<S>(Rect::new(x, y, 80.0, 80.0), style.radius(40.0));
    let (Some(quarter), Some(leaf)) = (a_box::<S>(rect, quarter), a_box::<S>(rect, leaf)) else {
        return;
    };
    let (Some(below), Some(above)) = (circle(4.0, 4.0), circle(-36.0, -36.0)) else {
        return;
    };
    let inside = [8..88, 8..88];
    expect_alike::<S>(inside.clone(), &quarter, |x, y| below.at(x, y), "a quarter");
    let cut_by_both = |x, y| {
        let [Rgba(one), Rgba(other)] = [below.at(x, y), above.at(x, y)];
        Rgba(std::array::from_fn(|at| one[at].max(other[at])))
    };
    expect_alike::<S>(inside, &leaf, cut_by_both, "a leaf");
    assert_eq!([quarter.at(100, 48), leaf.at(100, 48)], [WHITE; 2]);
}

pub fn an_arc_gets_long_as_its_layer_gets_narrower<S: TestBackend>() {
    let style = QuadStyle::fill(RED).border(2.0, BLUE);
    let style = style.with_radii(Radii::each([20.0, 0.0, 0.0, 8.0]));
    let narrowed = shown::<S>(|scene| {
        let layer = scene.push_layer();
        scene[layer].quads.insert(BOX, style);
        scene[layer].set_stretch([-22.0, -26.0]);
    });
    let small = Rect::new(BOX.x, BOX.y, BOX.w - 22.0, BOX.h - 26.0);
    let (Some(narrowed), Some(small)) = (narrowed, a_box::<S>(small, style)) else {
        return;
    };
    let whole = [0..SIDE, 0..SIDE];
    expect_alike::<S>(whole, &narrowed, |x, y| small.at(x, y), "narrowed");
}

pub fn each_corner_of_a_picture_looks_as_if_all_had_its_radius<S: TestBackend>() {
    let picture = |radii: Radii| {
        shown::<S>(|scene| {
            let image = insert_image::<S>(scene, 255);
            let layer = scene.push_layer();
            let style = whole(image).with_radii(radii);
            scene[layer].pictures.insert(BOX, style);
        })
    };
    let Some(mixed) = picture(Radii::each(RADII)) else {
        return;
    };
    for (quarter, radius) in quarters().into_iter().zip(RADII) {
        let Some(alike) = picture(Radii::all(radius)) else {
            return;
        };
        let what = format!("a radius of {radius}");
        expect_alike::<S>(quarter, &mixed, |x, y| alike.at(x, y), &what);
    }
}
