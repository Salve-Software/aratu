mod back_look;
mod set;
mod transition;
mod way_back;

use crate::host::testing;
use crate::host::wishes::take_requests;
use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::Scene;
use aratu_shell::{Appearance, BackEdge, BackPreview, Config};

use crate::back::{can_go_back, go_back, preview};
use crate::host::{environment, flush, gestures};
use crate::{
    Element, Headless, Rgba, Signal, Stack, animation, column, effect, memo, mount, on_cleanup,
    row, saved, signal, stack, text,
};

const WIDTH: f32 = 400.0;
const COLORS: [Rgba; 4] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 255, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(255, 255, 0),
];

fn shown(scene: &Scene) -> Vec<(usize, f32)> {
    let mut found = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        if layer.opacity() == 0.0 {
            continue;
        }
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            let color = COLORS.iter().position(|color| *color == style.fill);
            if let Some(color) = color.filter(|_| rect.w > 0.0) {
                found.push((color, rect.x + layer.offset()[0]));
            }
        }
    }
    found
}

fn screen(color: usize) -> Element {
    column().fill().background(COLORS[color])
}

fn moved(progress: f32) -> BackPreview {
    BackPreview::Moved { progress, by: 0.0 }
}

fn flush(scene: &mut Scene) -> usize {
    flush::flush(scene, WIDTH, 800.0, 1.0)
}

fn settle(scene: &mut Scene) {
    for _ in 0..200 {
        let moving = animation::advance(1.0 / 60.0);
        flush(scene);
        if !moving {
            return;
        }
    }
    panic!("still moving after three seconds");
}

fn start(nav: Stack<usize>) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, screen), WIDTH, 800.0, 1.0);
    scene
}

#[test]
fn a_pushed_screen_slides_in_from_the_right_over_the_one_below() {
    let nav = Stack::new(0);
    let mut scene = start(nav);
    assert_eq!(shown(&scene), [(0, 0.0)]);

    nav.push(1);
    flush(&mut scene);
    assert_eq!(
        shown(&scene),
        [(0, 0.0), (1, WIDTH)],
        "mounted out of sight"
    );

    let mut last = WIDTH;
    for _ in 0..6 {
        animation::advance(1.0 / 60.0);
        flush(&mut scene);
        let [(0, below), (1, above)] = shown(&scene)[..] else {
            panic!("{:?}", shown(&scene));
        };
        assert!(above < last, "{above} after {last}");
        let aside = (WIDTH - above) * 0.3;
        assert!((below + aside).abs() <= 1.0, "{below} against {aside}");
        last = above;
    }
    settle(&mut scene);
    assert_eq!(shown(&scene), [(1, 0.0)], "the one below is not drawn");
    assert_eq!(nav.depth(), 2);
}

#[test]
fn a_screen_without_a_color_has_that_of_the_app() {
    environment::set_colors(&Config {
        background: COLORS[2],
        dark_background: Some(COLORS[3]),
        ..Config::default()
    });
    let nav = Stack::new(0);
    let plain = |number: usize| text(format!("Screen {number}"));
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, plain), WIDTH, 800.0, 1.0);
    assert_eq!(shown(&scene), [], "nothing is below the first one");

    nav.push(1);
    flush(&mut scene);
    animation::advance(1.0 / 60.0);
    flush(&mut scene);
    let [(2, x)] = shown(&scene)[..] else {
        panic!("{:?}", shown(&scene));
    };
    assert!(x > 0.0 && x < WIDTH, "{x}");
    settle(&mut scene);
    assert_eq!(shown(&scene), [(2, 0.0)]);

    environment::set_appearance(Appearance::Dark);
    flush(&mut scene);
    assert_eq!(shown(&scene), [(3, 0.0)]);
}

#[test]
fn a_transition_places_no_node() {
    let nav = Stack::new(0);
    let mut scene = start(nav);
    nav.push(1);
    flush(&mut scene);

    for _ in 0..10 {
        animation::advance(1.0 / 60.0);
        assert_eq!(flush(&mut scene), 0);
    }
}

#[test]
fn a_popped_screen_slides_away_and_is_unmounted_at_the_end() {
    let gone = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&gone);
    let nav = Stack::new(0);
    let mut scene = Scene::new();
    let root = stack(nav, move |color| {
        let sink = Rc::clone(&sink);
        on_cleanup(move || sink.borrow_mut().push(color));
        screen(color)
    });
    mount(&mut scene, root, WIDTH, 800.0, 1.0);
    nav.push(1);
    settle(&mut scene);

    assert!(nav.pop());
    assert_eq!(nav.depth(), 1);
    animation::advance(1.0 / 60.0);
    flush(&mut scene);
    assert_eq!(shown(&scene).len(), 2, "both show on the way");
    assert!(gone.borrow().is_empty());

    settle(&mut scene);
    assert_eq!(shown(&scene), [(0, 0.0)]);
    assert_eq!(*gone.borrow(), [1]);
    assert!(!nav.pop(), "the first screen stays");
}

#[test]
fn a_covered_screen_keeps_its_state_and_its_layout() {
    let count: Signal<Option<Signal<u32>>> = signal(None);
    let nav = Stack::new(0);
    let mut scene = Scene::new();
    let root = stack(nav, move |color| match color {
        0 => {
            let taps = signal(0_u32);
            count.set(Some(taps));
            screen(0).child(text(move || format!("{} taps", taps.get())))
        }
        _ => screen(color),
    });
    mount(&mut scene, root, WIDTH, 800.0, 1.0);
    let taps = count.get().expect("built");
    nav.push(1);
    settle(&mut scene);
    taps.set(7);
    flush(&mut scene);

    nav.pop();
    settle(&mut scene);
    assert_eq!(count.get().map(Signal::get), Some(7), "the same signal");
    assert_eq!(shown(&scene), [(0, 0.0)]);
}

#[test]
fn a_finger_drags_the_screen_away_and_lets_it_go_on() {
    let nav = Stack::new(0).swipe_back(true);
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);

    testing::pointer_down(&mut scene, 20.0, 400.0, true, 0.0);
    testing::pointer_move(40.0, 400.0, 0.1);
    testing::pointer_move(140.0, 400.0, 0.2);
    flush(&mut scene);
    assert_eq!(shown(&scene), [(0, -90.0), (1, 100.0)], "under the finger");

    testing::pointer_up(&scene, 140.0, 400.0, 0.5);
    assert_eq!(nav.depth(), 2, "a quarter of the way, at rest: it returns");
    settle(&mut scene);
    assert_eq!(shown(&scene), [(1, 0.0)]);

    testing::pointer_down(&mut scene, 20.0, 400.0, true, 1.0);
    testing::pointer_move(40.0, 400.0, 1.01);
    testing::pointer_move(140.0, 400.0, 1.05);
    testing::pointer_up(&scene, 140.0, 400.0, 1.06);
    assert_eq!(nav.depth(), 1, "as far, but thrown");
    settle(&mut scene);
    assert_eq!(shown(&scene), [(0, 0.0)]);
}

#[test]
fn the_systems_back_gesture_slides_the_screen_as_far_as_it_went() {
    let nav = Stack::new(0);
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.25));
    flush(&mut scene);
    assert_eq!(
        shown(&scene),
        [(0, -90.0), (1, 100.0)],
        "a quarter of the way"
    );
    preview(BackPreview::Cancelled);
    settle(&mut scene);
    assert_eq!(
        (nav.depth(), shown(&scene)),
        (2, vec![(1, 0.0)]),
        "back where it was"
    );

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.6));
    flush(&mut scene);
    assert_eq!(shown(&scene), [(0, -48.0), (1, 240.0)], "more than half");
    assert!(go_back());
    assert_eq!(nav.depth(), 1);
    settle(&mut scene);
    assert_eq!(shown(&scene), [(0, 0.0)], "gone the rest of the way");

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(shown(&scene), [(0, 0.0)], "nothing below the first screen");
}

#[test]
fn a_drag_the_system_takes_puts_the_screen_back() {
    let nav = Stack::new(0).swipe_back(true);
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);

    testing::pointer_down(&mut scene, 20.0, 400.0, true, 0.0);
    testing::pointer_move(40.0, 400.0, 0.01);
    testing::pointer_move(340.0, 400.0, 0.05);
    gestures::pointer_cancel(0.06);
    settle(&mut scene);

    assert_eq!((nav.depth(), shown(&scene)), (2, vec![(1, 0.0)]));
}

#[test]
fn a_drag_does_nothing_where_the_platform_goes_back_otherwise() {
    let nav = Stack::new(0).swipe_back(false);
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);

    testing::pointer_down(&mut scene, 20.0, 400.0, true, 0.0);
    testing::pointer_move(200.0, 400.0, 0.01);
    testing::pointer_move(300.0, 400.0, 0.02);
    testing::pointer_up(&scene, 300.0, 400.0, 0.03);
    flush(&mut scene);

    assert_eq!(shown(&scene), [(1, 0.0)]);
}

#[test]
fn going_back_to_the_first_screen_skips_the_ones_between() {
    let nav = Stack::new(0);
    let mut scene = start(nav);
    for color in 1..4 {
        nav.push(color);
        settle(&mut scene);
    }

    assert!(nav.pop_to_root());
    animation::advance(1.0 / 60.0);
    flush(&mut scene);
    let colors: Vec<usize> = shown(&scene).iter().map(|(color, _)| *color).collect();
    assert_eq!(colors, [0, 3], "the last one leaves from over the first");
    settle(&mut scene);
    assert_eq!((nav.depth(), shown(&scene)), (1, vec![(0, 0.0)]));
}

#[test]
fn a_push_takes_the_place_of_a_screen_on_its_way_out() {
    let nav = Stack::new(0);
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);
    nav.pop();
    animation::advance(1.0 / 60.0);
    flush(&mut scene);

    nav.push(2);
    flush(&mut scene);
    assert_eq!(shown(&scene), [(0, 0.0), (2, WIDTH)]);
    settle(&mut scene);
    assert_eq!((nav.depth(), shown(&scene)), (2, vec![(2, 0.0)]));
}

#[test]
fn going_back_reaches_the_stack_that_is_in_sight() {
    let outer = Stack::new(0);
    let inner = Stack::new(1);
    let mut scene = Scene::new();
    let root = stack(outer, move |color| match color {
        0 => column().fill().child(stack(inner, screen)),
        _ => screen(color),
    });
    mount(&mut scene, root, WIDTH, 800.0, 1.0);
    assert!(!can_go_back());

    inner.push(2);
    settle(&mut scene);
    outer.push(3);
    settle(&mut scene);
    assert!(can_go_back());

    assert!(go_back());
    assert_eq!((outer.depth(), inner.depth()), (1, 2), "the one on top");
    settle(&mut scene);
    assert!(go_back());
    assert_eq!(
        (outer.depth(), inner.depth()),
        (1, 1),
        "then the one inside"
    );
    settle(&mut scene);
    assert!(!go_back(), "nowhere left to go");
}

#[test]
fn a_tap_during_a_transition_does_not_reach_the_screen_below() {
    let nav = Stack::new(0);
    let taps = signal(0);
    let mut scene = Scene::new();
    let root = stack(nav, move |color| match color {
        0 => screen(0).child(
            row()
                .size(WIDTH, 100.0)
                .on_tap(move || taps.update(|taps| *taps += 1)),
        ),
        _ => screen(color),
    });
    mount(&mut scene, root, WIDTH, 800.0, 1.0);
    let tap = |scene: &mut Scene, at: f64| {
        testing::pointer_down(scene, 10.0, 50.0, true, at);
        testing::pointer_up(scene, 10.0, 50.0, at + 0.05);
    };
    tap(&mut scene, 0.0);
    assert_eq!(taps.get(), 1);

    nav.push(1);
    animation::advance(1.0 / 60.0);
    flush(&mut scene);
    tap(&mut scene, 1.0);
    assert_eq!(taps.get(), 1);
}

#[test]
fn a_screen_on_its_way_out_takes_no_taps() {
    let nav = Stack::with_screens(0, [1]);
    let taps = signal(0);
    let mut app = Headless::new(WIDTH, 800.0, 1.0, move || {
        stack(nav, move |color| {
            let close = move || {
                taps.update(|taps| *taps += 1);
                nav.pop();
            };
            screen(color).on_tap(close)
        })
    });
    for _ in 0..3 {
        app.tap_at(200.0, 400.0);
    }
    assert_eq!((taps.get(), nav.depth()), (1, 1));
    app.settle();
    app.tap_at(200.0, 400.0);
    assert_eq!(taps.get(), 2, "the one below is touched again");
}

#[test]
fn another_screen_is_said_once_it_is_there_and_not_for_one_that_stays() {
    let nav = Stack::new(0).swipe_back(true);
    let mut scene = start(nav);
    assert!(
        !take_requests().shows_another_screen,
        "the first one is no news"
    );
    nav.push(1);
    flush(&mut scene);
    assert!(!take_requests().shows_another_screen, "not on its way");
    settle(&mut scene);
    assert!(take_requests().shows_another_screen, "once it is there");
    assert!(!take_requests().shows_another_screen, "and once");

    testing::pointer_down(&mut scene, 20.0, 400.0, true, 0.0);
    testing::pointer_move(40.0, 400.0, 0.1);
    testing::pointer_move(140.0, 400.0, 0.2);
    testing::pointer_up(&scene, 140.0, 400.0, 0.5);
    settle(&mut scene);
    assert!(
        !take_requests().shows_another_screen,
        "the same screen came back"
    );

    nav.pop();
    settle(&mut scene);
    assert!(take_requests().shows_another_screen, "the one below");
}

#[test]
fn what_depends_on_the_current_screen_follows_the_one_on_top() {
    let nav = Stack::new(0);
    let read = Rc::new(RefCell::new(Vec::new()));
    let told = Rc::clone(&read);
    let current = memo(move || nav.current());
    effect(move || told.borrow_mut().push(current.get()));
    let mut scene = start(nav);
    nav.push(1);
    nav.push(2);
    settle(&mut scene);
    nav.pop();
    assert_eq!(nav.current(), 1, "though the other one still leaves");
    settle(&mut scene);
    nav.set([0, 3]);
    settle(&mut scene);
    nav.pop_to_root();
    settle(&mut scene);
    assert_eq!(*read.borrow(), [0, 1, 2, 1, 3, 0]);
}

#[test]
fn a_tap_waits_for_what_comes_in_with_its_screen() {
    let nav = Stack::new(0);
    let is_saved = signal(false);
    let mut app = Headless::new(WIDTH, 800.0, 1.0, move || {
        stack(nav, move |number| {
            let button = row().size(120.0, 60.0);
            let button = match number {
                0 => button.child(text("New")).on_tap(move || nav.push(1)),
                _ => button
                    .child(text("Save"))
                    .on_tap(move || is_saved.set(true)),
            };
            screen(number).child(button)
        })
    });
    app.tap("New");
    app.tap("Save");
    assert!(is_saved.get());
}

#[test]
#[should_panic(expected = "beside the screen")]
fn a_tap_beside_the_screen_is_told() {
    let far = || {
        row()
            .fill()
            .child(row().width(500.0).shrink(0.0))
            .child(text("Far").on_tap(|| {}))
    };
    Headless::new(WIDTH, 800.0, 1.0, far).tap("Far");
}

#[test]
fn the_open_screens_are_restored_without_an_animation() {
    let nav = Stack::saved("screens", 0);
    nav.push(1);
    nav.push(2);
    nav.push(3);
    nav.pop();
    let state = saved::save();
    animation::reset();

    saved::restore(&state);
    let nav = Stack::saved("screens", 0);
    let scene = start(nav);
    assert_eq!(nav.depth(), 3, "without the screen that was closing");
    assert_eq!(shown(&scene), [(2, 0.0)]);
    assert!(!animation::needs_frames());

    assert!(nav.pop());
    assert_eq!(nav.depth(), 2);
}

#[test]
fn a_stack_that_was_not_saved_starts_with_its_first_screen() {
    saved::restore(&saved::save());
    assert_eq!(Stack::saved("other screens", 0).depth(), 1);
}
