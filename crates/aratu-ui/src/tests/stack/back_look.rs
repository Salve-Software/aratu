//! Screens that follow the system's back gesture as the app says.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_scene::{Clip, Layer, Placement, Rect, Scene};
use aratu_shell::{BackEdge, BackPreview};

use super::{COLORS, WIDTH, flush, moved, screen, settle, start};
use crate::back::{go_back, preview};
use crate::host::{baking, testing};
use crate::{
    BackGesture, BackLook, Curve, Headless, Rgba, ScreenLook, Stack, StackTransition, animation,
    clock, mount, on_cleanup, scroll, signal, stack, text, text_input,
};

const HEIGHT: f32 = 800.0;
const LEFT: BackPreview = BackPreview::Began(Some(BackEdge::Left));

fn shrunk(gesture: BackGesture) -> BackLook {
    let side = match gesture.edge {
        BackEdge::Left => 0.1,
        BackEdge::Right => -0.1,
    };
    BackLook {
        leaving: ScreenLook {
            scale: 1.0 - 0.2 * gesture.progress,
            offset: [side * gesture.size[0] * gesture.progress, 0.5 * gesture.by],
            opacity: 1.0 - gesture.completion,
            radius: 20.0 * gesture.progress,
        },
        shade: 0.6 * gesture.progress * (1.0 - gesture.completion),
        ..BackLook::default()
    }
}

fn settled(millis: f32) -> f32 {
    Curve::new(0.1, 0.1, 0.0, 1.0).at(millis / 180.0)
}

fn pass(scene: &mut Scene, millis: f32) {
    animation::advance(millis / 1000.0);
    flush(scene);
}

// From the lowest up.
fn shown(scene: &Scene) -> Vec<(usize, Placement)> {
    let mut found = Vec::new();
    for id in scene.order() {
        let place = scene[*id].placement();
        for style in scene[*id].quads.styles() {
            let color = COLORS.iter().position(|color| *color == style.fill);
            found.extend(color.filter(|_| place.opacity > 0.0).zip(Some(place)));
        }
    }
    found
}

fn colors(scene: &Scene) -> Vec<usize> {
    shown(scene).into_iter().map(|(color, _)| color).collect()
}

fn top(scene: &Scene) -> Placement {
    shown(scene).last().expect("a screen").1
}

fn is_black(layer: &Layer) -> bool {
    let mut styles = layer.quads.styles().iter();
    styles.any(|style| style.fill == Rgba::BLACK)
}

fn shade(scene: &Scene) -> f32 {
    let layers = scene.layers().iter().filter(|layer| is_black(layer));
    layers.map(Layer::opacity).fold(0.0, f32::max)
}

fn is_near(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.001
}

fn radii(clip: &Clip) -> Vec<f32> {
    let corners = clip.round_corners();
    corners.map(|corner| corner.radius).collect()
}

fn with_two_screens(nav: Stack<usize>) -> Scene {
    let mut scene = start(nav);
    nav.push(1);
    settle(&mut scene);
    scene
}

#[test]
fn the_screens_look_as_the_app_says_along_the_gesture() {
    for (edge, across) in [(BackEdge::Left, 20.0), (BackEdge::Right, -20.0)] {
        let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
        let mut scene = with_two_screens(nav);
        preview(BackPreview::Began(Some(edge)));
        preview(BackPreview::Moved {
            progress: 0.5,
            by: 30.0,
        });
        flush(&mut scene);

        let [(0, below), (1, leaving)] = shown(&scene)[..] else {
            panic!("{:?}", shown(&scene));
        };
        assert_eq!(below, Placement::default());
        assert!(is_near(shade(&scene), 0.3));
        assert_eq!(leaving.offset, [across, 15.0]);
        assert!(is_near(leaving.transform.matrix[0], 0.9));
        let clip = leaving.clip.expect("it is cut");
        let around = Rect::new(20.0 + across, 55.0, 360.0, 720.0);
        assert!(is_near(clip.rect.x, around.x) && is_near(clip.rect.y, around.y));
        assert!(is_near(clip.rect.w, around.w) && is_near(clip.rect.h, around.h));
        assert_eq!(radii(&clip), [9.0; 4], "as much smaller as the screen");
        assert_eq!(nav.depth(), 2);
    }
}

#[test]
fn a_released_screen_goes_the_rest_of_the_way_and_is_gone() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_two_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    assert!(go_back());
    assert_eq!(nav.depth(), 1, "at once");
    for millis in [60.0, 120.0] {
        pass(&mut scene, 60.0);
        let leaving = top(&scene);
        assert!(is_near(leaving.opacity, 1.0 - settled(millis)));
        assert!(is_near(leaving.transform.matrix[0], 0.9), "where it was");
        assert_eq!(colors(&scene), [0, 1]);
    }
    pass(&mut scene, 61.0);
    assert_eq!(shown(&scene), [(0, Placement::default())]);
    assert_eq!(shade(&scene), 0.0);
    assert!(!animation::needs_frames(), "with no other animation");
}

#[test]
fn a_cancelled_screen_goes_back_the_way_it_came() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_two_screens(nav);
    preview(LEFT);
    preview(BackPreview::Moved {
        progress: 0.5,
        by: -40.0,
    });
    preview(BackPreview::Cancelled);
    pass(&mut scene, 90.0);
    let left = 1.0 - settled(90.0);
    let leaving = top(&scene);
    assert!(is_near(leaving.transform.matrix[0], 1.0 - 0.1 * left));
    assert!((leaving.offset[1] + 20.0 * left).abs() < 1.0);
    assert_eq!(leaving.opacity, 1.0);

    settle(&mut scene);
    assert_eq!(shown(&scene), [(1, Placement::default())]);
    assert_eq!(nav.depth(), 2);
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(shown(&scene), [(1, Placement::default())], "it is over");
}

#[test]
fn a_gesture_that_went_nowhere_is_over_when_it_is_cancelled() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_two_screens(nav);
    preview(LEFT);
    flush(&mut scene);
    assert_eq!(colors(&scene), [0, 1]);
    preview(BackPreview::Cancelled);
    flush(&mut scene);
    assert_eq!(colors(&scene), [1]);
    assert!(!animation::needs_frames());
}

#[test]
fn the_app_is_asked_once_for_each_point_of_the_gesture() {
    let asked = Rc::new(Cell::new(0));
    let times = Rc::clone(&asked);
    let nav = Stack::with_screens(0, [1]).back_look(move |gesture| {
        times.set(times.get() + 1);
        Some(shrunk(gesture))
    });
    let mut scene = with_two_screens(nav);
    assert_eq!(asked.get(), 0);
    preview(LEFT);
    flush(&mut scene);
    assert_eq!(asked.get(), 1);
    for step in 1..=3_u8 {
        preview(moved(0.2 * f32::from(step)));
        flush(&mut scene);
        assert_eq!(asked.get(), 1 + usize::from(step));
    }
    preview(BackPreview::Cancelled);
    settle(&mut scene);
    asked.set(0);
    preview(LEFT);
    assert_eq!(asked.get(), 1, "also where the one before had been");
}

fn with_full_pages(nav: Stack<usize>, radius: f32) -> Scene {
    let page = move |color: usize| {
        let row = |at: usize| text(format!("{color} and {at}")).padding(10.0);
        let rows = scroll().fill().radius(radius).children((0..60).map(row));
        screen(color).padding(12.0).child(rows)
    };
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, page), WIDTH, HEIGHT, 1.0);
    nav.push(1);
    settle(&mut scene);
    scene
}

fn take_changes(scene: &mut Scene) -> u32 {
    let order = scene.order().to_vec();
    let changes = order.into_iter().map(|id| {
        let layer = &mut scene[id];
        layer.quads.take_changes() + layer.glyphs.take_changes() + layer.pictures.take_changes()
    });
    changes.sum()
}

#[test]
fn a_finger_that_is_followed_places_no_node_and_writes_no_slot() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_full_pages(nav, 30.0);
    take_changes(&mut scene);
    preview(LEFT);
    flush(&mut scene);
    take_changes(&mut scene);
    for step in 1..10_u8 {
        preview(BackPreview::Moved {
            progress: 0.1 * f32::from(step),
            by: 3.0 * f32::from(step),
        });
        assert_eq!(flush(&mut scene), 0);
        assert_eq!(take_changes(&mut scene), 0);
    }
    go_back();
    for _ in 0..8 {
        pass(&mut scene, 20.0);
        assert_eq!(take_changes(&mut scene), 0);
    }
}

#[test]
fn at_rest_a_look_adds_no_layer_and_no_corner() {
    let seen = |scene: &Scene| {
        let layers = scene.order().iter().map(|id| scene[*id].placement());
        layers
            .filter(|place| place.opacity > 0.0)
            .collect::<Vec<_>>()
    };
    let round = |scene: &Scene| seen(scene).iter().filter(|it| it.has_round_clip()).count();
    let without = seen(&with_full_pages(Stack::new(0), 0.0));
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_full_pages(nav, 0.0);
    assert_eq!(seen(&scene), without);
    let count = scene.order().len();

    preview(LEFT);
    flush(&mut scene);
    assert_eq!((round(&scene), scene.order().len()), (0, count));
    preview(moved(0.5));
    flush(&mut scene);
    let counts = (round(&scene), scene.order().len());
    assert_eq!(counts, (1, count), "its corners do not reach the list");
    preview(BackPreview::Cancelled);
    settle(&mut scene);
    assert_eq!((seen(&scene), scene.order().len()), (without, count));
}

#[test]
fn what_scrolls_in_a_screen_is_cut_along_its_corners_too() {
    let nav = Stack::new(0).back_look(|_| {
        Some(BackLook {
            leaving: ScreenLook {
                radius: 100.0,
                ..ScreenLook::default()
            },
            ..BackLook::default()
        })
    });
    let mut scene = with_full_pages(nav, 30.0);
    preview(LEFT);
    flush(&mut scene);
    let clips = scene.order().iter().filter_map(|id| scene[*id].clip());
    let inside = clips.filter(|clip| clip.rect == Rect::new(12.0, 12.0, 376.0, 776.0));
    let mut radii: Vec<_> = inside.flat_map(|clip| radii(&clip)).collect();
    radii.dedup();
    assert_eq!(radii, [30.0, 100.0], "of the screen below and of this one");
}

type Tracks = Vec<(usize, Vec<Placement>)>;

fn tracks(scene: &Scene) -> Tracks {
    let layers = scene.layers().iter().enumerate();
    let tracks = layers.filter_map(|(at, layer)| Some((at, layer.track()?.places().to_vec())));
    tracks.collect()
}

fn assert_same_way(scene: &mut Scene, tracks: &Tracks) {
    let steps = tracks[0].1.len();
    for step in 1..steps - 1 {
        pass(scene, 1000.0 / 120.0);
        for (layer, places) in tracks {
            let (shown, planned) = (scene.layers()[*layer].placement(), places[step]);
            let [clip, planned_clip] = [shown, planned].map(|place| place.clip);
            assert!(is_near(shown.opacity, planned.opacity), "{step}");
            for axis in [0, 1] {
                let apart = shown.offset[axis] - planned.offset[axis];
                assert!(apart.abs() <= 0.5, "{step}: rounded to a pixel");
            }
            let scales = [shown, planned].map(|place| place.transform.matrix[0]);
            assert!(is_near(scales[0], scales[1]), "{step}");
            assert_eq!(clip.is_some(), planned_clip.is_some(), "{step}");
            if let Some((clip, planned)) = clip.zip(planned_clip) {
                let (now, then) = (radii(&clip), radii(&planned));
                assert_eq!(now.len(), then.len(), "{step}: {now:?} and {then:?}");
                let mut both = now.into_iter().zip(then);
                assert!(both.all(|(one, other)| (one - other).abs() <= 0.05));
            }
        }
    }
}

#[test]
fn the_rest_of_the_way_needs_no_frames() {
    for is_released in [true, false] {
        let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
        let mut scene = with_full_pages(nav, 30.0);
        preview(LEFT);
        preview(BackPreview::Moved {
            progress: 0.7,
            by: 60.0,
        });
        flush(&mut scene);
        if is_released {
            go_back();
        } else {
            preview(BackPreview::Cancelled);
        }
        flush(&mut scene);
        clock::set_override(Some(clock::now()));
        assert!(baking::bake(&mut scene));
        assert!(!animation::needs_frames());
        let tracks = tracks(&scene);
        assert!(tracks.len() >= 3, "the screen, what it scrolls, the shade");
        assert!((22..=24).contains(&tracks[0].1.len()), "180 ms");
        baking::unbake();
        flush(&mut scene);
        clock::set_override(None);
        assert_same_way(&mut scene, &tracks);
    }
}

fn with_three_screens(nav: Stack<usize>) -> (Scene, Rc<RefCell<Vec<usize>>>) {
    let gone = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&gone);
    let root = stack(nav, move |color| {
        let sink = Rc::clone(&sink);
        on_cleanup(move || sink.borrow_mut().push(color));
        screen(color)
    });
    let mut scene = Scene::new();
    mount(&mut scene, root, WIDTH, HEIGHT, 1.0);
    (scene, gone)
}

#[test]
fn another_gesture_ends_the_one_that_was_on_its_way() {
    let nav = Stack::with_screens(0, [1, 2]).back_look(|gesture| Some(shrunk(gesture)));
    let (mut scene, gone) = with_three_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    go_back();
    pass(&mut scene, 60.0);
    assert_eq!((colors(&scene), nav.depth()), (vec![1, 2], 2));

    preview(LEFT);
    preview(moved(0.25));
    flush(&mut scene);
    assert_eq!((colors(&scene), nav.depth()), (vec![0, 1], 2));
    assert_eq!(*gone.borrow(), [2]);
    assert!(is_near(top(&scene).transform.matrix[0], 0.95));
    go_back();
    settle(&mut scene);
    assert_eq!((colors(&scene), nav.depth()), (vec![0], 1));
}

#[test]
fn a_gesture_after_another_takes_as_long() {
    let nav = Stack::with_screens(0, [1, 2]).back_look(|gesture| Some(shrunk(gesture)));
    let (mut scene, _) = with_three_screens(nav);
    for left in [2, 1] {
        preview(LEFT);
        preview(moved(0.5));
        go_back();
        pass(&mut scene, 60.0);
        assert!(is_near(top(&scene).opacity, 1.0 - settled(60.0)));
        settle(&mut scene);
        assert_eq!((colors(&scene), nav.depth()), (vec![left - 1], left));
    }
}

#[test]
fn a_finger_that_waits_holds_the_screen_where_it_is() {
    let nav = Stack::with_screens(0, [1, 2]).back_look(|gesture| Some(shrunk(gesture)));
    let (mut scene, _) = with_three_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    go_back();
    pass(&mut scene, 60.0);
    preview(LEFT);
    preview(moved(0.5));
    pass(&mut scene, 300.0);
    assert_eq!((colors(&scene), nav.depth()), (vec![0, 1], 2));
    assert!(is_near(top(&scene).transform.matrix[0], 0.9));
    assert!(!animation::needs_frames());
}

#[test]
fn going_back_again_without_a_finger_slides_the_next_screen_away() {
    let nav = Stack::with_screens(0, [1, 2]).back_look(|gesture| Some(shrunk(gesture)));
    let (mut scene, _) = with_three_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    go_back();
    pass(&mut scene, 60.0);
    assert!(go_back());
    pass(&mut scene, 60.0);
    assert_eq!((colors(&scene), nav.depth()), (vec![0, 1], 1));
    let next = top(&scene);
    assert!(next.offset[0] > 1.0 && next.opacity == 1.0, "{next:?}");
    settle(&mut scene);
    assert_eq!(shown(&scene), [(0, Placement::default())]);
}

#[test]
fn a_screen_that_opens_ends_the_gesture() {
    for is_released in [true, false] {
        let nav = Stack::with_screens(0, [1]).back_look(|gesture| Some(shrunk(gesture)));
        let (mut scene, gone) = with_three_screens(nav);
        preview(LEFT);
        preview(moved(0.5));
        if is_released {
            go_back();
            pass(&mut scene, 60.0);
        }
        nav.push(2);
        pass(&mut scene, 60.0);
        let under = usize::from(!is_released);
        assert_eq!(colors(&scene), [under, 2]);
        assert_eq!(gone.borrow().len(), usize::from(is_released));
        assert!(top(&scene).offset[0] > 1.0, "it slides in");

        preview(moved(0.8));
        settle(&mut scene);
        assert_eq!(shown(&scene), [(2, Placement::default())]);
        assert!(go_back());
        settle(&mut scene);
        assert_eq!(shown(&scene), [(under, Placement::default())]);
    }
}

#[test]
fn other_screens_change_as_usual_under_a_finger() {
    for goes_to_the_first in [false, true] {
        let nav = Stack::with_screens(0, [1, 2]).back_look(|gesture| Some(shrunk(gesture)));
        let (mut scene, _) = with_three_screens(nav);
        preview(LEFT);
        preview(moved(0.5));
        if goes_to_the_first {
            nav.pop_to_root();
        } else {
            nav.set([0, 1, 3]);
        }
        pass(&mut scene, 60.0);
        let expected = if goes_to_the_first { [0, 2] } else { [2, 3] };
        assert_eq!(colors(&scene), expected);
        let place = top(&scene);
        assert!(place.offset[0] > 1.0, "it slides: {place:?}");
        assert!(is_near(place.transform.matrix[0], 1.0));
    }
}

#[test]
fn a_finger_on_the_screen_takes_it_from_the_system() {
    let nav = Stack::new(0)
        .swipe_back(true)
        .back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_two_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    testing::pointer_down(&mut scene, 100.0, 400.0, true, 0.0);
    testing::pointer_move(120.0, 400.0, 0.1);
    testing::pointer_move(220.0, 400.0, 0.2);
    flush(&mut scene);
    let place = top(&scene);
    assert_eq!((place.offset, place.clip), ([100.0, 0.0], None));
}

#[test]
fn a_field_is_left_when_the_finger_lets_go() {
    let (nav, is_focused) = (Stack::new(1), signal(true));
    let nav = nav.back_look(|gesture| Some(shrunk(gesture)));
    let mut app = Headless::new(WIDTH, HEIGHT, 1.0, move || {
        stack(nav, move |number| match number {
            2 => text_input(signal(String::new())).focused(is_focused),
            _ => screen(number),
        })
    });
    nav.push(2);
    app.settle();
    is_focused.set(true);
    app.preview_back(LEFT);
    app.preview_back(moved(0.5));
    assert!(is_focused.get(), "it may still be cancelled");
    assert!(app.go_back());
    assert!(!is_focused.get());
}

#[test]
fn screens_with_no_look_stay_until_the_gesture_ends() {
    let nav = Stack::with_screens(0, [1, 2]);
    let nav = nav.back_look(move |gesture| (nav.depth() == 3).then(|| shrunk(gesture)));
    let (mut scene, _) = with_three_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(colors(&scene), [1, 2], "this one has a look");
    go_back();
    settle(&mut scene);

    preview(LEFT);
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(shown(&scene), [(1, Placement::default())]);
    preview(BackPreview::Cancelled);
    flush(&mut scene);
    assert!(!animation::needs_frames());

    preview(LEFT);
    preview(moved(0.5));
    assert!(go_back());
    pass(&mut scene, 60.0);
    assert_eq!((colors(&scene), nav.depth()), (vec![0, 1], 1));
    let leaving = top(&scene);
    assert!(leaving.offset[0] > 1.0 && leaving.opacity == 1.0);
}

#[test]
fn going_back_with_a_button_has_no_look() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = with_two_screens(nav);
    preview(BackPreview::Began(None));
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(shown(&scene), [(1, Placement::default())]);
    go_back();
    pass(&mut scene, 60.0);
    assert!(top(&scene).offset[0] > 1.0, "it slides away");
}

#[test]
fn a_screen_that_is_still_coming_goes_back_as_it_came() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let mut scene = start(nav);
    nav.push(1);
    pass(&mut scene, 60.0);
    let before = top(&scene).offset[0];
    preview(LEFT);
    preview(moved(0.5));
    pass(&mut scene, 20.0);
    assert!(top(&scene).offset[0] < before, "it goes on");
    assert!(is_near(top(&scene).transform.matrix[0], 1.0));
    go_back();
    settle(&mut scene);
    assert_eq!((colors(&scene), nav.depth()), (vec![0], 1));
}

#[test]
fn the_screen_that_leaves_is_in_front_until_it_is_gone() {
    let fade = StackTransition::fade().enters_in_front();
    let nav = Stack::with_screens(0, [1, 2])
        .transition(fade)
        .back_look(|gesture| Some(shrunk(gesture)));
    let (mut scene, _) = with_three_screens(nav);
    nav.pop();
    settle(&mut scene);
    assert_eq!(colors(&scene), [1]);
    preview(LEFT);
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(colors(&scene), [0, 1]);
    go_back();
    pass(&mut scene, 60.0);
    assert_eq!(colors(&scene), [0, 1]);
}

#[test]
fn the_first_screen_darkens_one_that_was_put_below_it() {
    let nav = Stack::new(0).back_look(|gesture| Some(shrunk(gesture)));
    let (mut scene, _) = with_three_screens(nav);
    nav.set([1, 0]);
    settle(&mut scene);
    preview(LEFT);
    preview(moved(0.5));
    flush(&mut scene);
    assert_eq!(colors(&scene), [1, 0]);
    assert!(is_near(shade(&scene), 0.3));
}

#[test]
fn a_look_for_the_screen_below_takes_the_place_of_the_transition() {
    let nav = Stack::new(0).back_look(|gesture| {
        Some(BackLook {
            below: ScreenLook {
                scale: 0.8 + 0.2 * gesture.progress,
                opacity: gesture.progress,
                ..ScreenLook::default()
            },
            backdrop: 0.7,
            ..BackLook::default()
        })
    });
    let mut scene = with_two_screens(nav);
    preview(LEFT);
    preview(moved(0.5));
    flush(&mut scene);
    let [(0, below), (1, leaving)] = shown(&scene)[..] else {
        panic!("{:?}", shown(&scene));
    };
    assert!(is_near(below.transform.matrix[0], 0.9) && is_near(below.opacity, 0.5));
    assert_eq!(below.offset, [0.0, 0.0], "and not aside");
    assert_eq!(leaving, Placement::default());
    assert!(is_near(shade(&scene), 0.7), "behind it");
    let has_black = |id: &&_| is_black(&scene[**id]) && scene[**id].opacity() > 0.0;
    let lowest = scene.order().iter().find(has_black).expect("black");
    let below = scene.order().iter().position(|id| id == lowest);
    let screens = scene.order().iter().map(|id| scene[*id].quads.styles());
    let mut first = screens.map(|styles| styles.iter().any(|style| style.fill == COLORS[0]));
    assert!(below < first.position(|is_first| is_first));
}
