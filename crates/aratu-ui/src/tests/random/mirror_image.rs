//! A screen that runs from right to left is the mirror image of the same one from left to right.

use aratu_scene::Scene;

use super::screen::{Live, Page, screen};
use super::{Random, change, first_page, flush, rest};
use crate::host::{environment, mounting, testing};
use crate::tests::marks::{Mark, marks};
use crate::tests::seeds;
use crate::{Selection, mount, signal};

const LETTER: i64 = 1;
const PARTS_OF_A_POINT: f32 = 32.0;
const CHANGES: u32 = 12;

// What it is, where it is, its colors and how clear it is.
type Shown = ([i64; 4], [i64; 4]);

// Letters run as those of their language, and only the lines that they are in are mirrored.
fn boxes(page: &Page) -> Vec<Shown> {
    mounting::reset();
    environment::set_right_to_left(page.is_mirrored);
    let live = Live::of(page);
    let (width, height, scale) = page.size;
    let mut scene = Scene::new();
    mount(
        &mut scene,
        screen(signal(page.clone()), live),
        width,
        height,
        scale,
    );
    for (at, to) in live.scrolled.iter().zip(page.scrolled) {
        at.set(to);
    }
    flush(&mut scene);
    rest(&mut scene);
    testing::show_thumbs(&mut scene);
    let window = (width * PARTS_OF_A_POINT).round() as i64;
    let shown = |mark: Mark| {
        let [kind, x, y, w, h, color, other, .., opacity, _] = mark.look;
        let x = if page.is_mirrored { window - x - w } else { x };
        (kind != LETTER).then_some(([x, y, w, h], [kind, color, other, opacity]))
    };
    marks(&scene, false).into_iter().filter_map(shown).collect()
}

fn without_a_like(one: &[Shown], other: &[Shown], slack: i64) -> Vec<Shown> {
    let is_like = |(place, look): &Shown, (there, seen): &Shown| {
        let mut sides = place.iter().zip(there);
        look == seen && sides.all(|(here, there)| (here - there).abs() <= slack)
    };
    let mut others = other.to_vec();
    let is_alone = |it: &&Shown| {
        let at = others.iter().position(|other| is_like(it, other));
        at.map(|at| others.swap_remove(at)).is_none()
    };
    one.iter().filter(is_alone).copied().collect()
}

#[test]
fn a_mirrored_screen_is_the_mirror_image_of_the_other() {
    let (seeds, mut count) = (seeds(60), 0);
    let least = 10 * seeds.len();
    for seed in seeds {
        let mut random = Random(seed);
        let mut ids = 5;
        let mut page = first_page(&mut random, ids, seed);
        let changes = (0..CHANGES).map(|_| change(&mut page, &mut random, &mut ids));
        let story: Vec<_> = changes.collect();
        page.picked = Selection::default();
        page.ink.clear();
        let [from_left, from_right] = [false, true].map(|is_mirrored| {
            boxes(&Page {
                is_mirrored,
                ..page.clone()
            })
        });
        count += from_left.len();
        let slack = (PARTS_OF_A_POINT / page.size.2).ceil() as i64;
        let lost = without_a_like(&from_left, &from_right, slack);
        let added = without_a_like(&from_right, &from_left, slack);
        assert!(
            lost.is_empty() && added.is_empty(),
            "seed {seed} after {story:?}, of {} boxes\nonly from the left: {lost:?}\nonly from the \
             right: {added:?}\n{page:#?}",
            from_left.len()
        );
    }
    assert!(count > least, "{count} boxes");
}
