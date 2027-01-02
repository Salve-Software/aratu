//! Screens that change in another way than sliding.

use aratu_scene::Scene;
use aratu_shell::{BackEdge, BackPreview};

use super::{COLORS, WIDTH, flush, moved, screen, settle, start};
use crate::back::{go_back, preview};
use crate::host::{baking, testing};
use crate::{
    Curve, Element, Rgba, Signal, Spring, Stack, StackTransition, Transition, animate, animation,
    clock, column, mount, row, signal, stack,
};

const DECELERATE: Curve = Curve::new(1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 1.0);
const ACCELERATE: Curve = Curve::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0 / 3.0);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    color: usize,
    opacity: f32,
    left: f32,
    scale: f32,
}

fn look(color: usize, opacity: f32) -> Look {
    Look {
        color,
        opacity,
        left: 0.0,
        scale: 1.0,
    }
}

// From the lowest up.
fn looks(scene: &Scene) -> Vec<Look> {
    let mut found = Vec::new();
    for id in scene.order() {
        let place = scene[*id].placement();
        for (rect, style) in scene[*id]
            .quads
            .rects()
            .iter()
            .zip(scene[*id].quads.styles())
        {
            let color = COLORS.iter().position(|color| *color == style.fill);
            let is_seen = rect.w > 0.0 && place.opacity > 0.0;
            if let Some(color) = color.filter(|_| is_seen) {
                found.push(Look {
                    color,
                    opacity: place.opacity,
                    left: rect.x + place.offset[0],
                    scale: place.transform.matrix[0],
                });
            }
        }
    }
    found
}

fn assert_looks(scene: &Scene, expected: &[Look]) {
    let found = looks(scene);
    let is_near = |(one, other): (&Look, &Look)| {
        let parts = [
            (one.opacity, other.opacity),
            (one.scale, other.scale),
            (one.left / WIDTH, other.left / WIDTH),
        ];
        one.color == other.color && parts.iter().all(|(one, other)| (one - other).abs() < 0.003)
    };
    let is_same = found.len() == expected.len() && found.iter().zip(expected).all(is_near);
    assert!(is_same, "{found:?}, and not {expected:?}");
}

fn pass(scene: &mut Scene, millis: f32) {
    animation::advance(millis / 1000.0);
    flush(scene);
}

fn as_in_fragments() -> StackTransition {
    StackTransition::new(Transition::fade(), Transition::fade())
        .enter(0.5, DECELERATE)
        .exit(0.4, ACCELERATE)
        .enters_in_front()
}

fn entered(millis: f32) -> f32 {
    1.0 - (1.0 - millis / 500.0).powi(2)
}

fn left(millis: f32) -> f32 {
    1.0 - (millis / 400.0).powi(2)
}

#[test]
fn each_screen_takes_its_time_along_its_curve() {
    let nav = Stack::new(0).transition(as_in_fragments());
    let mut scene = start(nav);
    for (opens, comes, goes) in [(true, 1, 0), (false, 0, 1)] {
        if opens {
            nav.push(1);
        } else {
            nav.pop();
        }
        flush(&mut scene);
        assert_looks(&scene, &[look(goes, 1.0)]);
        for step in 1..=3_u8 {
            pass(&mut scene, 100.0);
            let at = f32::from(step) * 100.0;
            assert_looks(&scene, &[look(goes, left(at)), look(comes, entered(at))]);
        }
        pass(&mut scene, 150.0);
        assert_looks(&scene, &[look(comes, entered(450.0))]);
        assert!(animation::needs_frames());
        pass(&mut scene, 60.0);
        assert_looks(&scene, &[look(comes, 1.0)]);
        assert!(!animation::needs_frames(), "half a second at most");
    }
    assert_eq!(nav.depth(), 1);
}

#[test]
fn a_screen_that_was_opening_closes_as_it_came() {
    for transition in [as_in_fragments(), StackTransition::fade()] {
        let nav = Stack::new(0).transition(transition);
        let mut scene = start(nav);
        nav.push(1);
        flush(&mut scene);
        let mut passed = vec![looks(&scene)];
        for _ in 0..10 {
            pass(&mut scene, 20.0);
            passed.push(looks(&scene));
        }

        assert!(nav.pop());
        flush(&mut scene);
        assert_eq!(Some(&looks(&scene)), passed.last(), "it does not jump");
        if transition == as_in_fragments() {
            for before in passed.iter().rev().skip(1) {
                pass(&mut scene, 20.0);
                assert_looks(&scene, before);
            }
        }
        settle(&mut scene);
        assert_eq!((nav.depth(), looks(&scene)), (1, vec![look(0, 1.0)]));
    }
}

#[test]
fn a_screen_that_was_closing_gives_its_place_to_another() {
    let nav = Stack::new(0).transition(as_in_fragments());
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);
    nav.pop();
    pass(&mut scene, 200.0);

    nav.push(2);
    flush(&mut scene);
    assert_looks(&scene, &[look(0, 1.0)]);
    pass(&mut scene, 200.0);
    assert_looks(&scene, &[look(0, left(200.0)), look(2, entered(200.0))]);
    settle(&mut scene);
    assert_eq!((nav.depth(), looks(&scene)), (2, vec![look(2, 1.0)]));
}

#[test]
fn several_screens_go_at_once_to_the_first_one() {
    let nav = Stack::new(0).transition(as_in_fragments());
    let mut scene = start(nav);
    for color in 1..4 {
        nav.push(color);
        settle(&mut scene);
    }
    assert!(nav.pop_to_root());
    pass(&mut scene, 200.0);
    assert_looks(&scene, &[look(3, left(200.0)), look(0, entered(200.0))]);
    settle(&mut scene);
    assert_eq!((nav.depth(), looks(&scene)), (1, vec![look(0, 1.0)]));
}

#[test]
fn a_finger_moves_a_timed_change_as_far_as_it_goes() {
    let nav = Stack::new(0)
        .swipe_back(true)
        .transition(StackTransition::fade().enter(0.4, DECELERATE));
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);

    testing::pointer_down(&mut scene, 20.0, 400.0, true, 0.0);
    testing::pointer_move(40.0, 400.0, 0.1);
    testing::pointer_move(140.0, 400.0, 0.2);
    flush(&mut scene);
    assert_looks(&scene, &[look(0, 1.0), look(1, 0.75)]);
    testing::pointer_up(&scene, 140.0, 400.0, 0.5);
    settle(&mut scene);
    assert_eq!((nav.depth(), looks(&scene)), (2, vec![look(1, 1.0)]));

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.4));
    flush(&mut scene);
    assert_looks(&scene, &[look(0, 1.0), look(1, 0.6)]);
    preview(BackPreview::Cancelled);
    pass(&mut scene, 1.0);
    let [_, above] = looks(&scene)[..] else {
        panic!("{:?}", looks(&scene));
    };
    assert!((0.6..0.7).contains(&above.opacity), "{above:?}");
    pass(&mut scene, 200.0);
    assert!(animation::needs_frames(), "a spring takes it back");
    settle(&mut scene);
    assert_eq!((nav.depth(), looks(&scene)), (2, vec![look(1, 1.0)]));

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.5));
    assert!(go_back());
    settle(&mut scene);
    assert_eq!((nav.depth(), looks(&scene)), (1, vec![look(0, 1.0)]));
}

#[test]
fn a_screen_that_is_thrown_goes_on_with_a_spring() {
    let thrown = |transition: StackTransition, millis_on_its_way: Option<f32>| {
        let nav = Stack::new(0).swipe_back(true).transition(transition);
        let mut scene = start(nav);
        nav.push(1);
        match millis_on_its_way {
            Some(millis) => pass(&mut scene, millis),
            None => settle(&mut scene),
        }
        testing::pointer_down(&mut scene, 200.0, 400.0, true, 0.0);
        testing::pointer_move(150.0, 400.0, 0.1);
        testing::pointer_move(50.0, 400.0, 0.2);
        testing::pointer_move(149.0, 400.0, 0.21);
        testing::pointer_up(&scene, 149.0, 400.0, 0.22);
        assert_eq!(nav.depth(), 1);
        let mut way = Vec::new();
        while animation::needs_frames() {
            pass(&mut scene, 20.0);
            way.push(looks(&scene));
        }
        way
    };
    let fade = StackTransition::fade();
    let timed = fade.enter(0.1, ACCELERATE);
    assert_eq!(thrown(timed, None), thrown(fade, None), "from its place");
    let steps = thrown(timed, Some(50.0)).len();
    assert!(steps > 10, "and from half way, after {steps} steps");
}

#[test]
fn the_first_screen_stays_when_the_one_over_it_is_thrown_away() {
    for transition in [StackTransition::slide(), StackTransition::fade()] {
        let covered = if transition == StackTransition::slide() {
            -0.3 * WIDTH
        } else {
            0.0
        };
        let nav = Stack::new(0).swipe_back(true).transition(transition);
        let mut scene = start(nav);
        nav.push(1);
        settle(&mut scene);
        testing::pointer_down(&mut scene, 20.0, 400.0, true, 0.0);
        testing::pointer_move(40.0, 400.0, 0.01);
        testing::pointer_move(390.0, 400.0, 0.02);
        testing::pointer_up(&scene, 390.0, 400.0, 0.03);
        while animation::needs_frames() {
            pass(&mut scene, 8.0);
            let first = looks(&scene)[0];
            assert_eq!((first.color, first.opacity), (0, 1.0));
            assert!((covered..=0.0).contains(&first.left), "{first:?}");
        }
        assert_eq!(looks(&scene), [look(0, 1.0)]);
    }
}

#[test]
fn a_stack_may_wait_for_the_end_of_the_systems_gesture() {
    let nav = Stack::new(0)
        .transition(as_in_fragments())
        .back_preview(false);
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.8));
    flush(&mut scene);
    assert_looks(&scene, &[look(1, 1.0)]);
    preview(BackPreview::Cancelled);
    assert!(!animation::needs_frames());

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(moved(0.8));
    assert!(go_back());
    pass(&mut scene, 200.0);
    assert_looks(&scene, &[look(1, left(200.0)), look(0, entered(200.0))]);
}

#[test]
fn a_screen_looks_as_told_ahead_and_under_another() {
    let ahead = Transition::fade().scale(0.8).offset([20.0, 0.0]);
    let covered = Transition::still().scale(1.2).slide([-0.5, 0.0]);
    let transition = StackTransition::new(ahead, covered).enter(1.0, Curve::LINEAR);
    let nav = Stack::new(0).transition(transition);
    let mut scene = start(nav);
    nav.push(1);
    pass(&mut scene, 500.0);
    let below = Look {
        left: -0.25 * WIDTH,
        scale: 1.1,
        ..look(0, 1.0)
    };
    let above = Look {
        left: 10.0,
        scale: 0.9,
        ..look(1, 0.5)
    };
    assert_looks(&scene, &[below, above]);
    settle(&mut scene);
    assert_looks(&scene, &[look(1, 1.0)]);
}

#[test]
fn a_change_with_no_time_is_over_at_once() {
    let at_once = StackTransition::fade().enter(0.0, Curve::EASE_IN);
    let nav = Stack::new(0).transition(at_once);
    let mut scene = start(nav);
    assert_looks(&scene, &[look(0, 1.0)]);
    nav.push(1);
    pass(&mut scene, 1.0);
    assert_looks(&scene, &[look(1, 1.0)]);
    nav.pop();
    pass(&mut scene, 1.0);
    assert_eq!((nav.depth(), looks(&scene)), (1, vec![look(0, 1.0)]));
    assert!(!animation::needs_frames());
}

#[test]
fn the_spring_of_a_change_is_the_one_it_was_given() {
    let after = |transition: StackTransition| {
        let nav = Stack::new(0).transition(transition);
        let mut scene = start(nav);
        nav.push(1);
        pass(&mut scene, 100.0);
        looks(&scene).last().map(|above| above.opacity)
    };
    let quick = StackTransition::fade().spring(Spring::new(8.0, 1.0));
    assert!(after(quick) > after(StackTransition::fade()));
    assert_eq!(StackTransition::default(), StackTransition::slide());
}

#[test]
fn the_times_of_both_sides_are_given_in_any_order() {
    let fade = StackTransition::fade();
    let enter_first = fade.enter(0.5, DECELERATE).exit(0.4, ACCELERATE);
    let exit_first = fade.exit(0.4, ACCELERATE).enter(0.5, DECELERATE);
    assert_eq!(enter_first, exit_first);
    let with_one = fade.enter(0.5, DECELERATE);
    assert_eq!(with_one, with_one.exit(0.5, DECELERATE));
    assert_eq!(with_one, fade.exit(0.5, DECELERATE));
}

#[test]
fn a_screen_comes_back_in_front_with_a_spring_too() {
    let nav = Stack::new(0).transition(as_in_fragments().spring(Spring::new(3.0, 1.0)));
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);
    nav.pop();
    pass(&mut scene, 100.0);
    let [behind, in_front] = looks(&scene)[..] else {
        panic!("{:?}", looks(&scene));
    };
    assert_eq!((behind.color, in_front.color), (1, 0));
    assert!((behind.opacity + in_front.opacity - 1.0).abs() < 0.001);
    settle(&mut scene);
    assert_eq!(looks(&scene), [look(0, 1.0)]);
}

fn with_a_button(nav: Stack<usize>, taps: Signal<Vec<usize>>) -> Element {
    stack(nav, move |number| {
        let tapped = move || taps.update(|taps| taps.push(number));
        let button = row().size(WIDTH, 100.0).on_tap(tapped);
        let page = column().fill().child(button.background(COLORS[number]));
        if number == 0 { page } else { page.child(row()) }
    })
}

fn tap(scene: &mut Scene, y: f32, at: f64) {
    testing::pointer_down(scene, 10.0, y, true, at);
    testing::pointer_up(scene, 10.0, y, at + 0.05);
}

#[test]
fn touches_go_to_the_screen_that_comes_and_not_through_it() {
    let taps = signal(Vec::new());
    let nav = Stack::new(0).transition(as_in_fragments());
    let mut scene = Scene::new();
    mount(&mut scene, with_a_button(nav, taps), WIDTH, 800.0, 1.0);
    nav.push(1);
    pass(&mut scene, 100.0);
    tap(&mut scene, 50.0, 1.0);
    assert_eq!(taps.get(), [1]);
    settle(&mut scene);
    tap(&mut scene, 50.0, 2.0);
    assert_eq!(taps.get(), [1, 1]);

    nav.pop();
    pass(&mut scene, 100.0);
    tap(&mut scene, 50.0, 3.0);
    assert_eq!(taps.get(), [1, 1, 0], "before the change is over");
}

#[test]
fn an_empty_screen_keeps_touches_from_the_one_below() {
    for transition in [as_in_fragments(), StackTransition::fade()] {
        let taps = signal(0);
        let nav = Stack::new(0).transition(transition);
        let root = stack(nav, move |number| match number {
            0 => screen(0).on_tap(move || taps.update(|taps| *taps += 1)),
            _ => column().fill(),
        });
        let mut scene = Scene::new();
        mount(&mut scene, root, WIDTH, 800.0, 1.0);
        nav.push(1);
        pass(&mut scene, 100.0);
        assert_eq!(looks(&scene).len(), 1, "the one below is seen");
        tap(&mut scene, 400.0, 1.0);
        settle(&mut scene);
        tap(&mut scene, 400.0, 2.0);
        assert_eq!(taps.get(), 0);
    }
}

#[test]
fn an_empty_screen_in_front_keeps_touches_from_the_one_that_goes() {
    let taps = signal(0);
    let nav = Stack::new(0).transition(as_in_fragments());
    let root = stack(nav, move |number| match number {
        0 => column().fill(),
        _ => screen(1).on_tap(move || taps.update(|taps| *taps += 1)),
    });
    let mut scene = Scene::new();
    mount(&mut scene, root, WIDTH, 800.0, 1.0);
    nav.push(1);
    settle(&mut scene);
    nav.pop();
    pass(&mut scene, 100.0);
    assert_eq!(looks(&scene).len(), 1, "it is still seen");
    tap(&mut scene, 400.0, 1.0);
    assert_eq!(taps.get(), 0);
}

#[test]
fn screens_opened_one_right_after_the_other_take_the_time_of_one() {
    let nav = Stack::new(0).transition(as_in_fragments());
    let mut scene = start(nav);
    nav.push(1);
    pass(&mut scene, 100.0);
    nav.push(2);
    flush(&mut scene);
    assert_looks(&scene, &[look(0, left(100.0)), look(1, entered(100.0))]);
    pass(&mut scene, 490.0);
    assert!(animation::needs_frames());
    pass(&mut scene, 20.0);
    assert!(!animation::needs_frames());
    assert_eq!((nav.depth(), looks(&scene)), (3, vec![look(2, 1.0)]));
}

#[test]
fn a_timed_change_is_played_without_frames() {
    for opens in [true, false] {
        let nav = Stack::new(0).transition(as_in_fragments());
        let mut scene = start(nav);
        nav.push(1);
        if !opens {
            settle(&mut scene);
            nav.pop();
        }
        flush(&mut scene);
        clock::set_override(Some(clock::now()));
        assert!(baking::bake(&mut scene));
        assert!(!animation::needs_frames());
        let layers = scene.layers().iter().enumerate();
        let tracks: Vec<_> = layers
            .filter_map(|(at, layer)| Some((at, layer.track()?.places().to_vec())))
            .collect();
        assert_eq!(tracks.len(), 2, "the two screens");
        baking::unbake();
        clock::set_override(None);
        flush(&mut scene);
        for step in 1..60 {
            pass(&mut scene, 1000.0 / 120.0);
            for (layer, places) in &tracks {
                let (shown, baked) = (scene.layers()[*layer].placement(), places[step]);
                assert!((shown.opacity - baked.opacity).abs() < 0.001, "{step}");
            }
        }
    }
}

// Half way through a step a backend passes between the two placements around it. The button that opened
// the other screen may be on its way back for longer than the slide.
#[test]
fn a_screen_that_another_one_covers_is_whole_until_it_is_gone() {
    for button_goes_on in [false, true] {
        let nav = Stack::new(0);
        let size = signal(1.0);
        let below = move |number: usize| {
            let button = row().size(80.0, 40.0).scale(move || size.get());
            screen(number).child(button)
        };
        let mut scene = Scene::new();
        mount(&mut scene, stack(nav, below), WIDTH, 800.0, 1.0);
        nav.push(1);
        if button_goes_on {
            animate(size, 0.9, Spring::new(1.0, 1.0));
        }
        flush(&mut scene);
        clock::set_override(Some(clock::now()));
        assert!(baking::bake(&mut scene));
        clock::set_override(None);
        let covered = scene.layers().iter().find_map(|layer| {
            let is_covered = layer.quads.styles().iter().any(|it| it.fill == COLORS[0]);
            layer.track().filter(|_| is_covered)
        });
        let track = covered.expect("a track of the screen below");
        let halves = 2 * (track.places().len() as u32 - 1);
        let shown = |half: &u32| track.at(track.start() + track.step() * *half / 2).opacity;
        let seen: Vec<_> = (0..=halves).map(|half| shown(&half)).collect();
        let whole = seen.iter().take_while(|opacity| **opacity == 1.0).count();
        assert!(seen[whole..].iter().all(|it| *it == 0.0), "{seen:?}");
        let is_gone_at_the_end = whole as u32 == halves;
        assert_eq!(is_gone_at_the_end, !button_goes_on, "{whole} of {halves}");
        baking::unbake();
        animation::reset();
    }
}

#[test]
fn a_shade_darkens_the_screen_that_is_behind() {
    let nav = Stack::new(0).transition(StackTransition::fade().shade(0.4));
    let mut scene = start(nav);
    let shade = |scene: &Scene| {
        let mut layers = scene.order().iter().map(|id| &scene[*id]);
        let is_shade = |style: &aratu_scene::QuadStyle| style.fill == Rgba::BLACK;
        let shade = layers.find(|layer| layer.quads.styles().iter().any(is_shade));
        shade.map(|layer| layer.placement().opacity)
    };
    nav.push(1);
    pass(&mut scene, 100.0);
    let above = looks(&scene)[1].opacity;
    let found = shade(&scene).expect("a shade");
    assert!((found - 0.4 * above).abs() < 0.001, "{found} for {above}");
}
