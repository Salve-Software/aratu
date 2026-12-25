//! A page that the app scales, moves and cuts along round corners in each frame, as it does while a
//! finger goes back or two of them zoom.

use std::time::Duration;

use aratu_scene::{Clip, Placement, Radii, Rect, ScrollView, Track, Transform};

use crate::pages::{Stack, list_clip, whole};
use crate::window::{HEIGHT, REFRESH, WIDTH};

const STEPS: u32 = 30;
const RADIUS: f32 = 18.0;
const WINDOW: u64 = (WIDTH * HEIGHT) as u64;
const PAUSE: Duration = Duration::from_millis(150);

#[derive(Clone, Copy)]
struct Look {
    scale: [f32; 2],
    offset: [f32; 2],
    radius: f32,
}

const AT_REST: Look = Look {
    scale: [1.0, 1.0],
    offset: [0.0, 0.0],
    radius: 0.0,
};

fn zoomed(part: f32) -> Look {
    Look {
        scale: [1.0 + 2.0 * part; 2],
        ..AT_REST
    }
}

fn shrunk(part: f32) -> Look {
    Look {
        scale: [1.0 - 0.12 * part; 2],
        offset: [18.0, 25.0].map(|by: f32| (by * part).round()),
        radius: RADIUS * part,
    }
}

impl Stack {
    fn look_as(&mut self, look: Look) {
        let [x, y] = look.offset;
        let center = [WIDTH as f32 / 2.0 + x, HEIGHT as f32 / 2.0 + y];
        let transform = Transform::around_axes(center, look.scale, 0.0);
        let shown = |rect: Rect| transform.bounds(rect.at(rect.x + x, rect.y + y));
        let radius = look.radius * look.scale[0].min(look.scale[1]);
        let page = Clip::rounded(shown(whole()), Radii::all(radius));
        let list = Clip::from(shown(list_clip(0.0))).within(&page);
        let clips = [Some(page).filter(|_| look.radius > 0.0), Some(list)];
        for (layer, clip) in self.above.into_iter().zip(clips) {
            self.window.scene[layer].place(Placement {
                offset: look.offset,
                transform,
                clip,
                ..Placement::default()
            });
        }
    }
}

fn at_rest() -> Stack {
    let mut stack = Stack::new();
    stack.window.tree.compositor_mut().can_scale = true;
    let base = stack.above[1];
    let view = ScrollView {
        base,
        scrolls: [false, true],
    };
    stack.window.scene.set_scroll_view(base, Some(view));
    stack.look_as(AT_REST);
    stack.window.frame();
    stack
}

fn follow(stack: &mut Stack, look: impl Fn(f32) -> Look) -> Vec<u64> {
    stack.look_as(look(0.0));
    stack.window.frame();
    let mut step = |step: u32| {
        stack.look_as(look(step as f32 / STEPS as f32));
        stack.window.frame().0.pixels
    };
    (1..=STEPS).map(&mut step).collect()
}

fn windows_drawn(look: impl Fn(f32) -> Look) -> f32 {
    let drawn = follow(&mut at_rest(), look);
    drawn.iter().sum::<u64>() as f32 / WINDOW as f32
}

fn largest_share(stack: &Stack) -> f32 {
    let places = stack.window.tree.compositor().places();
    places.map(|place| place.scale[0]).fold(0.0, f32::max)
}

#[test]
fn a_page_is_drawn_again_as_much_as_its_corners_change() {
    let only_moved = |part| Look {
        offset: shrunk(part).offset,
        ..AT_REST
    };
    let only_rounded = |part| Look {
        radius: shrunk(part).radius,
        ..AT_REST
    };
    let with_the_same_corners = |part| Look {
        radius: RADIUS,
        ..shrunk(part)
    };
    let with_no_corners = |part| Look {
        radius: 0.0,
        ..shrunk(part)
    };
    assert_eq!(windows_drawn(only_moved), 0.0);
    assert_eq!(windows_drawn(with_no_corners), 0.0);
    assert_eq!(windows_drawn(with_the_same_corners), 0.0);
    for (name, drawn) in [
        ("rounded", windows_drawn(only_rounded)),
        ("shrunk too", windows_drawn(shrunk)),
    ] {
        assert!(drawn < 2.6, "{name}: {drawn} windows in {STEPS} frames");
    }
}

#[test]
fn a_page_that_is_let_go_as_it_shrinks_is_not_drawn_again() {
    let mut stack = at_rest();
    follow(&mut stack, shrunk);
    let from = stack
        .above
        .map(|layer| stack.window.scene[layer].placement());
    for (layer, place) in stack.above.into_iter().zip(from) {
        let gone = Placement {
            opacity: 0.0,
            ..place
        };
        let track = Track::new(stack.window.now, Duration::from_millis(180), [place, gone]);
        stack.window.scene.play_track(layer, track);
    }
    let drawn = [(); 21].map(|()| stack.window.frame().0.pixels);
    assert_eq!(drawn, [0; 21]);
}

#[test]
fn what_is_zoomed_is_never_shown_much_larger_than_drawn() {
    let mut stack = at_rest();
    let mut drawn = Vec::new();
    for step in (1..=STEPS).chain((0..STEPS).rev()) {
        stack.look_as(zoomed(step as f32 / STEPS as f32));
        drawn.push(stack.window.frame().0.pixels);
        let share = largest_share(&stack);
        assert!(share < 1.16, "{share} at step {step}");
    }
    let most = drawn.iter().max().expect("frames");
    assert!(*most <= WINDOW * 11 / 10, "{drawn:?}");
    let count = drawn.iter().filter(|pixels| **pixels > WINDOW / 4).count();
    assert!(count <= 16, "drawn {count} times: {drawn:?}");
}

#[test]
fn what_comes_in_sight_of_a_page_that_gets_wider_and_flatter_is_drawn() {
    let mut stack = at_rest();
    for step in 0..=6 {
        let part = step as f32 / 20.0;
        stack.look_as(Look {
            scale: [1.0 + part, 3.0 - 2.0 * part],
            ..AT_REST
        });
        stack.window.frame();
        let shown = stack.window.tree.compositor().picture([WIDTH, HEIGHT]);
        let last_column = (shown.chunks_exact(4)).skip(WIDTH as usize - 1);
        for (y, color) in last_column.step_by(WIDTH as usize).enumerate() {
            assert_eq!(color, [250, 240, 230, 255], "at {y} in step {step}");
        }
    }
}

#[test]
fn a_page_that_stops_on_the_way_is_drawn_in_its_own_size() {
    for look in [shrunk, zoomed] {
        let mut stack = at_rest();
        for step in 1..=8 {
            stack.look_as(look(step as f32 / 80.0));
            stack.window.frame();
        }
        let due = stack.window.tree.sharpens_at().expect("it was scaled");
        let is_soon = due - stack.window.now + REFRESH < PAUSE;
        assert!(is_soon, "it is not waited for long");
        let early = stack.window.tree.sharpen(stack.window.now).unwrap();
        assert_eq!(early.pixels, 0, "it may go on");
        let work = stack.window.tree.sharpen(due).unwrap();
        assert!(work.pixels > 0);
        stack.window.expect_the_scene();
        assert_eq!(stack.window.tree.sharpens_at(), None);
        assert_eq!(stack.window.frame().0.pixels, 0);
    }
}

#[test]
fn a_page_put_in_another_size_at_once_is_drawn_in_it() {
    let mut stack = at_rest();
    for look in [shrunk(1.0), AT_REST, zoomed(0.5)] {
        stack.look_as(look);
        stack.window.frame();
        stack.window.expect_the_scene();
        assert_eq!(stack.window.tree.sharpens_at(), None);
        stack.window.tree.rest().unwrap();
    }
}
