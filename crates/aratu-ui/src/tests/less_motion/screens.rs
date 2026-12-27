use aratu_shell::{BackEdge, BackPreview};

use super::{LESS, VIEW, calm, drawn, open};
use crate::{
    Curve, Element, Headless, Rgba, Spring, Stack, StackTransition, Transition, column, stack,
};

const FRAME: f64 = 1.0 / 60.0;
const COLORS: [Rgba; 3] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(0, 255, 0),
];

fn screen(at: usize) -> Element {
    column().fill().background(COLORS[at])
}

fn left_and_opacity(app: &Headless, at: usize) -> Option<(f32, f32)> {
    let shown = drawn(app, COLORS[at]).into_iter().next();
    shown.map(|(place, opacity)| (place[0], opacity))
}

fn shade(app: &Headless) -> f32 {
    let shades = drawn(app, Rgba::BLACK).into_iter();
    shades.map(|(_, opacity)| opacity).fold(0.0, f32::max)
}

fn all_transitions() -> [StackTransition; 4] {
    [
        StackTransition::slide().spring(Spring::new(3.0, 0.5)),
        StackTransition::slide()
            .enter(0.4, Curve::EASE_OUT)
            .exit(0.2, Curve::LINEAR),
        StackTransition::slide().enters_in_front(),
        StackTransition::new(
            Transition::fade().scale(0.8),
            Transition::still().offset([0.0, 9.0]),
        ),
    ]
}

// Looks at each frame of a change. Nothing moves and nothing darkens, and the one below is whole.
fn fades_of(app: &mut Headless, (over, under): (usize, usize)) -> Vec<f32> {
    let mut seen = Vec::new();
    for _ in 0..200 {
        app.advance(FRAME);
        if !app.is_moving() {
            return seen;
        }
        let (left, opacity) = left_and_opacity(app, over).unwrap_or((0.0, 0.0));
        assert_eq!(left, 0.0, "{over} moves");
        let below = left_and_opacity(app, under);
        assert_eq!(below, Some((0.0, 1.0)), "{over} is at {seen:?}");
        assert_eq!(shade(app), 0.0);
        seen.push(opacity);
    }
    panic!("it moves for too long");
}

#[test]
fn screens_fade_over_each_other_whatever_the_app_has_them_do() {
    for transition in all_transitions() {
        let nav = Stack::new(0).transition(transition);
        let mut app = calm(move || stack(nav, screen));
        nav.push(1);
        let coming = fades_of(&mut app, (1, 0));
        assert!(coming.len() > 8 && coming.is_sorted(), "{coming:?}");
        assert_eq!(left_and_opacity(&app, 1), Some((0.0, 1.0)));

        nav.pop();
        let in_front = transition == StackTransition::slide().enters_in_front();
        if in_front {
            let back = fades_of(&mut app, (0, 1));
            assert!(back.len() > 8 && back.is_sorted(), "{back:?}");
        } else {
            let going = fades_of(&mut app, (1, 0));
            let falls = going.is_sorted_by(|one, other| one >= other);
            assert!(going.len() > 8 && falls, "{going:?}");
        }
        assert_eq!(left_and_opacity(&app, 0), Some((0.0, 1.0)));
        assert_eq!(left_and_opacity(&app, 1), None, "it is gone");
    }
}

#[test]
fn a_fade_that_the_app_chose_is_the_same_for_all() {
    let watched = |preferences| {
        let nav = Stack::new(0).transition(StackTransition::fade());
        let mut app = open(preferences, move || stack(nav, screen));
        nav.push(1);
        fades_of(&mut app, (1, 0))
    };
    assert_eq!(watched(LESS), watched(aratu_shell::Preferences::NONE));
}

#[test]
fn an_essential_transition_slides() {
    let ahead = Transition::still().slide([1.0, 0.0]).essential();
    let nav = Stack::new(0).transition(StackTransition::new(ahead, Transition::still()));
    let mut app = calm(move || stack(nav, screen));
    nav.push(1);
    app.advance(0.1);
    let (left, opacity) = left_and_opacity(&app, 1).expect("it is there");
    assert!((1.0..VIEW.0 - 1.0).contains(&left) && opacity == 1.0);
}

#[test]
fn a_screen_follows_the_finger_that_takes_it_back_and_goes_on_from_it() {
    let nav = Stack::new(0).swipe_back(true);
    let mut app = calm(move || stack(nav, screen));
    nav.push(1);
    app.settle();
    app.press([10.0, 200.0]);
    app.move_finger([160.0, 200.0], 0.2);
    let (left, opacity) = left_and_opacity(&app, 1).expect("it is there");
    assert!((left - 150.0).abs() < 15.0 && opacity == 1.0, "{left}");
    app.lift();
    app.advance(FRAME);
    let (further, _) = left_and_opacity(&app, 1).expect("it goes on");
    assert!(further > left && further < VIEW.0, "{further}");
    app.settle();
    assert_eq!((nav.depth(), left_and_opacity(&app, 1)), (1, None));

    nav.push(2);
    let coming = fades_of(&mut app, (2, 0));
    assert!(coming.len() > 8, "the next one fades again");
}

#[test]
fn a_screen_goes_on_from_the_back_gesture_of_the_system() {
    let nav = Stack::new(0);
    let mut app = calm(move || stack(nav, screen));
    nav.push(1);
    app.settle();
    for is_back in [false, true] {
        app.preview_back(BackPreview::Began(Some(BackEdge::Left)));
        app.preview_back(BackPreview::Moved {
            progress: 0.5,
            by: 0.0,
        });
        let (held, _) = left_and_opacity(&app, 1).expect("it follows");
        assert_eq!(held, 150.0);
        if is_back {
            app.go_back();
        } else {
            app.preview_back(BackPreview::Cancelled);
        }
        app.advance(FRAME);
        let (next, _) = left_and_opacity(&app, 1).expect("it goes on");
        assert!(next != held && next > 0.0 && next < VIEW.0, "{next}");
        app.settle();
    }
    assert_eq!(left_and_opacity(&app, 1), None);
}

#[test]
fn a_screen_on_its_way_is_there_as_the_user_asks_for_less() {
    let nav = Stack::new(0);
    let mut app = open(aratu_shell::Preferences::NONE, move || stack(nav, screen));
    nav.push(1);
    app.advance(0.1);
    app.set_reduced_motion(true);
    assert_eq!(left_and_opacity(&app, 1), Some((0.0, 1.0)));
    assert!(!app.is_moving());
    nav.pop();
    assert!(fades_of(&mut app, (1, 0)).len() > 8);

    app.set_reduced_motion(false);
    nav.push(2);
    app.advance(0.1);
    let (left, _) = left_and_opacity(&app, 2).expect("it comes");
    assert!(left > 1.0, "it slides again");
}

#[test]
fn a_screen_that_still_fades_as_the_user_wants_motion_again_is_the_last_to_do_so() {
    let nav = Stack::new(0);
    let mut app = calm(move || stack(nav, screen));
    nav.push(1);
    app.advance(0.1);
    app.set_reduced_motion(false);
    let (left, opacity) = left_and_opacity(&app, 1).expect("it is on its way");
    assert!(left == 0.0 && opacity < 1.0, "{left} at {opacity}");
    app.settle();

    nav.push(2);
    app.advance(0.1);
    let (left, opacity) = left_and_opacity(&app, 2).expect("it comes");
    assert!(left > 1.0 && opacity == 1.0, "{left} at {opacity}");
}
