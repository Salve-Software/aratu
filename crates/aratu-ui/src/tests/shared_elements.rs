use std::time::Duration;

use aratu_scene::{Layer, Rect, Scene};
use aratu_shell::{BackEdge, BackPreview};

use crate::back::preview;
use crate::host::{baking, flush, testing};
use crate::{
    Curve, Element, Headless, Rgba, Signal, Spring, Stack, StackTransition, Transition, animation,
    clock, column, mount, row, scroll, show, signal, stack,
};

const MARK: Rgba = Rgba::rgb(255, 0, 0);
const GROUND: Rgba = Rgba::rgb(0, 0, 255);

fn spring() -> Spring {
    Spring::new(3.0, 1.0)
}

fn flush(scene: &mut Scene) {
    flush::flush(scene, 300.0, 400.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush(&mut scene);
    scene
}

fn pass(scene: &mut Scene, seconds: f32) {
    animation::advance(seconds);
    flush(scene);
}

fn settle(scene: &mut Scene) {
    for _ in 0..600 {
        pass(scene, 1.0 / 60.0);
        if !animation::needs_frames() {
            return;
        }
    }
    panic!("still moving after ten seconds");
}

fn over(content: Element) -> Element {
    content.absolute().inset(0.0)
}

pub(super) fn boxes(scene: &Scene, color: Rgba) -> Vec<(&Layer, Rect)> {
    let mut shown = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement();
        let quads = layer.quads.rects().iter().zip(layer.quads.styles());
        for (rect, _) in quads.filter(|(rect, style)| style.fill == color && rect.w > 0.0) {
            let [x, y] = place.offset;
            let [wider, taller] = place.stretch;
            let drawn = Rect::new(rect.x + x, rect.y + y, rect.w + wider, rect.h + taller);
            if place.opacity > 0.0 {
                shown.push((layer, drawn));
            }
        }
    }
    shown
}

fn mark(scene: &Scene) -> Rect {
    let shown = boxes(scene, MARK);
    let places: Vec<Rect> = shown.iter().map(|(_, drawn)| *drawn).collect();
    assert_eq!(shown.len(), 1, "one mark shows: {places:?}");
    assert_eq!(shown[0].0.opacity(), 1.0, "it does not fade");
    places[0]
}

fn marked(width: f32, height: f32) -> Element {
    row()
        .size(width, height)
        .shrink(0.0)
        .background(MARK)
        .shared_element(|| "mark", spring())
}

fn is_near(one: Rect, other: Rect) -> bool {
    let sides = [
        (one.x, other.x),
        (one.y, other.y),
        (one.w, other.w),
        (one.h, other.h),
    ];
    sides.iter().all(|(one, other)| (one - other).abs() <= 1.0)
}

fn between(from: Rect, to: Rect, progress: f32) -> Rect {
    let at = |from: f32, to: f32| from + (to - from) * progress;
    Rect::new(
        at(from.x, to.x),
        at(from.y, to.y),
        at(from.w, to.w),
        at(from.h, to.h),
    )
}

fn tabs(selected: Signal<usize>) -> Element {
    let tab = |index: usize| {
        let is_selected = move || selected.get() == index;
        let line = move || marked(40.0 + 10.0 * index as f32, 4.0);
        column().size(100.0, 40.0).child(show(is_selected, line))
    };
    row().fill().children((0..3).map(tab))
}

fn line(tab: usize) -> Rect {
    Rect::new(tab as f32 * 100.0, 0.0, 40.0 + tab as f32 * 10.0, 4.0)
}

#[test]
fn an_element_goes_to_another_parent_from_where_it_was() {
    for (first, next) in [(0, 2), (2, 0)] {
        let selected = signal(first);
        let mut scene = open(tabs(selected));
        assert_eq!(mark(&scene), line(first), "at once, the first time");

        selected.set(next);
        flush(&mut scene);
        assert_eq!(mark(&scene), line(first), "it sets off from the other tab");
        pass(&mut scene, 0.1);
        let on_its_way = mark(&scene);
        assert!((20.0..180.0).contains(&on_its_way.x), "{on_its_way:?}");
        assert!((41.0..59.0).contains(&on_its_way.w), "{on_its_way:?}");
        settle(&mut scene);
        assert_eq!(mark(&scene), line(next));
        assert!(!animation::needs_frames());
    }
}

#[test]
fn an_element_sent_elsewhere_on_its_way_sets_off_from_where_it_is() {
    for is_baked in [false, true] {
        let start = clock::now();
        clock::set_override(Some(start));
        let selected = signal(0);
        let mut scene = open(tabs(selected));
        selected.set(2);
        flush(&mut scene);
        if is_baked {
            assert!(baking::bake(&mut scene));
            assert_eq!(mark(&scene), line(2), "where the track ends");
            clock::set_override(Some(start + Duration::from_millis(100)));
        } else {
            pass(&mut scene, 0.1);
        }

        selected.set(1);
        flush(&mut scene);
        clock::set_override(None);
        let turned = mark(&scene);
        assert!((20.0..180.0).contains(&turned.x), "{is_baked}: {turned:?}");
        settle(&mut scene);
        assert_eq!(mark(&scene), line(1));
    }
}

fn photo_and_viewer(is_open: Signal<bool>, transition: Option<Transition>) -> Element {
    let viewer = move || {
        let viewer = column()
            .fill()
            .background(GROUND)
            .child(marked(300.0, 200.0));
        match transition {
            Some(transition) => viewer.transition(transition),
            None => viewer,
        }
    };
    column()
        .fill()
        .child(row().height(100.0).shrink(0.0))
        .child(marked(60.0, 40.0))
        .child(over(show(move || is_open.get(), viewer)))
}

const SMALL: Rect = Rect::new(0.0, 100.0, 60.0, 40.0);
const LARGE: Rect = Rect::new(0.0, 0.0, 300.0, 200.0);

#[test]
fn an_element_over_another_with_its_key_comes_from_it_and_goes_back() {
    let is_open = signal(false);
    let mut scene = open(photo_and_viewer(is_open, None));
    assert_eq!(mark(&scene), SMALL);

    for _ in 0..2 {
        is_open.set(true);
        flush(&mut scene);
        assert_eq!(mark(&scene), SMALL, "the small one is hidden");
        settle(&mut scene);
        assert_eq!(mark(&scene), LARGE);

        is_open.set(false);
        flush(&mut scene);
        assert_eq!(mark(&scene), LARGE, "the small one, drawn as large");
        settle(&mut scene);
        assert_eq!(mark(&scene), SMALL);
    }
}

#[test]
fn an_element_sets_off_as_faded_as_one_past_full_shows() {
    let is_open = signal(false);
    let small = row().opacity(1.2).child(marked(60.0, 40.0));
    let viewer = move || column().fill().child(marked(300.0, 200.0));
    let root = column()
        .fill()
        .child(column().opacity(0.5).child(small))
        .child(over(show(move || is_open.get(), viewer)));
    let mut scene = open(root);
    let faded = |scene: &Scene| boxes(scene, MARK)[0].0.opacity();
    assert_eq!(faded(&scene), 0.5);

    is_open.set(true);
    flush(&mut scene);

    assert_eq!(faded(&scene), 0.5);
}

#[test]
fn an_element_goes_straight_while_the_content_it_came_in_slides_and_fades() {
    let is_open = signal(false);
    let transition = Transition::fade().slide([1.0, 0.0]);
    let mut scene = open(photo_and_viewer(is_open, Some(transition)));
    is_open.set(true);
    flush(&mut scene);
    assert_eq!(mark(&scene), SMALL);
    let on_straight_line = |scene: &Scene| {
        let shown = mark(scene);
        let progress = (shown.w - SMALL.w) / (LARGE.w - SMALL.w);
        let expected = between(SMALL, LARGE, progress);
        assert!(is_near(shown, expected), "{shown:?} for {expected:?}");
        progress
    };
    let mut last = 0.0;
    for _ in 0..12 {
        pass(&mut scene, 1.0 / 60.0);
        let progress = on_straight_line(&scene);
        let [(ground, place)] = boxes(&scene, GROUND)[..] else {
            panic!("the viewer shows");
        };
        assert!(progress > last, "{progress} after {last}");
        assert!((ground.opacity() - progress).abs() < 0.02, "they go along");
        assert!((place.x - 300.0 * (1.0 - progress)).abs() < 3.0);
        last = progress;
    }

    is_open.set(false);
    flush(&mut scene);
    assert!(
        on_straight_line(&scene) > last - 0.02,
        "back from where it is"
    );
    for _ in 0..12 {
        pass(&mut scene, 1.0 / 60.0);
        on_straight_line(&scene);
    }
    settle(&mut scene);
    assert_eq!(mark(&scene), SMALL);
    assert!(boxes(&scene, GROUND).is_empty());
}

#[test]
fn an_element_sets_off_from_where_one_with_two_scales_shows() {
    let is_open = signal(false);
    let viewer = || column().fill().child(marked(300.0, 200.0));
    let root = column()
        .fill()
        .child(row().height(100.0).shrink(0.0))
        .child(marked(60.0, 40.0).scale_axes([2.0, 1.0]))
        .child(over(show(move || is_open.get(), viewer)));
    let mut scene = open(root);
    is_open.set(true);
    flush(&mut scene);
    assert_eq!(mark(&scene), Rect::new(-30.0, 100.0, 120.0, 40.0));
    settle(&mut scene);
    assert_eq!(mark(&scene), LARGE);
}

#[test]
fn an_element_shows_once_while_one_screen_fades_into_another() {
    let is_first = signal(true);
    let screen = |side: f32| {
        column()
            .fill()
            .transition(Transition::fade())
            .child(row().height(side).shrink(0.0))
            .child(marked(side, side))
    };
    let first = show(move || is_first.get(), move || screen(100.0));
    let second = show(move || !is_first.get(), move || screen(50.0));
    let root = column().fill().child(over(first)).child(over(second));
    let mut scene = open(root);
    let (first, second) = (
        Rect::new(0.0, 100.0, 100.0, 100.0),
        Rect::new(0.0, 50.0, 50.0, 50.0),
    );
    assert_eq!(mark(&scene), first);
    is_first.set(false);
    flush(&mut scene);
    assert_eq!(mark(&scene), first);
    pass(&mut scene, 0.1);
    let on_its_way = mark(&scene);
    assert!((51.0..99.0).contains(&on_its_way.y), "{on_its_way:?}");
    settle(&mut scene);
    assert_eq!(mark(&scene), second);
    is_first.set(true);
    settle(&mut scene);
    settle(&mut scene);
    assert_eq!(mark(&scene), first);
}

fn screens(nav: Stack<usize>) -> Element {
    stack(nav, |screen| {
        let ground = column().fill().background(GROUND);
        match screen {
            0 => ground
                .child(row().height(100.0).shrink(0.0))
                .child(marked(60.0, 40.0)),
            _ => ground.child(marked(300.0, 200.0)),
        }
    })
}

#[test]
fn an_element_goes_between_two_screens_as_far_as_the_finger_goes() {
    let nav = Stack::new(0).swipe_back(true);
    let mut scene = open(screens(nav));
    assert_eq!(mark(&scene), SMALL);
    nav.push(1);
    flush(&mut scene);
    assert_eq!(mark(&scene), SMALL);
    pass(&mut scene, 0.1);
    let progress = (mark(&scene).w - SMALL.w) / (LARGE.w - SMALL.w);
    assert!((0.2..0.95).contains(&progress), "{progress}");
    assert!(is_near(mark(&scene), between(SMALL, LARGE, progress)));
    settle(&mut scene);
    assert_eq!(mark(&scene), LARGE);

    testing::pointer_down(&mut scene, 20.0, 300.0, true, 0.0);
    testing::pointer_move(40.0, 300.0, 0.1);
    testing::pointer_move(140.0, 300.0, 0.2);
    flush(&mut scene);
    let two_thirds = between(SMALL, LARGE, 2.0 / 3.0);
    assert!(is_near(mark(&scene), two_thirds), "{:?}", mark(&scene));
    testing::pointer_up(&scene, 140.0, 300.0, 0.5);
    settle(&mut scene);
    assert_eq!(mark(&scene), LARGE, "it was let go");

    preview(BackPreview::Began(Some(BackEdge::Left)));
    preview(BackPreview::Moved {
        progress: 0.75,
        by: 0.0,
    });
    flush(&mut scene);
    assert!(is_near(mark(&scene), between(SMALL, LARGE, 0.25)));
    assert!(nav.pop());
    settle(&mut scene);
    flush(&mut scene);
    assert_eq!(mark(&scene), SMALL);
    assert!(!animation::needs_frames());
}

#[test]
fn an_element_goes_whole_from_a_screen_to_another_that_fades() {
    let fades = StackTransition::new(Transition::fade(), Transition::fade())
        .enter(0.5, Curve::LINEAR)
        .exit(0.4, Curve::LINEAR);
    for (transition, back) in [(fades, 0.4), (fades.enters_in_front(), 0.5)] {
        let nav = Stack::new(0).transition(transition);
        let mut scene = open(screens(nav));
        for _ in 0..2 {
            nav.push(1);
            flush(&mut scene);
            assert_eq!(mark(&scene), SMALL);
            pass(&mut scene, 0.2);
            assert!(is_near(mark(&scene), between(SMALL, LARGE, 0.4)));
            settle(&mut scene);
            assert_eq!(mark(&scene), LARGE);

            nav.pop();
            flush(&mut scene);
            assert_eq!(mark(&scene), LARGE);
            pass(&mut scene, 0.1);
            let on_its_way = mark(&scene);
            let expected = between(LARGE, SMALL, 0.1 / back);
            assert!(
                is_near(on_its_way, expected),
                "{on_its_way:?}, {expected:?}"
            );
            settle(&mut scene);
            assert_eq!(mark(&scene), SMALL);
        }
    }
}

#[test]
fn a_flight_told_to_the_scene_goes_where_frames_would_take_it() {
    clock::set_override(Some(clock::now()));
    let nav = Stack::new(0);
    let mut scene = open(screens(nav));
    nav.push(1);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let tracks: Vec<_> = scene
        .layers()
        .iter()
        .map(|layer| layer.track().map(|track| track.places().to_vec()))
        .collect();
    assert!(tracks.iter().flatten().count() >= 3);
    baking::unbake();
    clock::set_override(None);
    flush(&mut scene);
    for step in 1..40 {
        animation::advance(1.0 / 120.0);
        flush(&mut scene);
        for (layer, track) in scene.layers().iter().zip(&tracks) {
            let Some(places) = track else { continue };
            let baked = places[step.min(places.len() - 1)];
            let shown = layer.placement();
            for axis in [0, 1] {
                assert!((shown.offset[axis] - baked.offset[axis]).abs() <= 1.0);
                assert!((shown.stretch[axis] - baked.stretch[axis]).abs() <= 1.0);
            }
            assert!((shown.opacity - baked.opacity).abs() < 0.01);
            assert_eq!(shown.clip.is_some(), baked.clip.is_some());
        }
    }
}

#[test]
fn an_element_goes_between_scrolled_lists_and_is_not_cut_on_its_way() {
    let is_right = signal(false);
    let list = move |right: bool, scrolled: f64| {
        let card = move || marked(80.0, 40.0);
        scroll()
            .size(150.0, 100.0)
            .shrink(0.0)
            .position(signal(scrolled))
            .child(row().height(60.0).shrink(0.0))
            .child(show(move || is_right.get() == right, card))
            .child(row().height(400.0).shrink(0.0))
    };
    let root = row()
        .fill()
        .child(list(false, 20.0))
        .child(list(true, 30.0));
    let mut scene = open(root);
    assert_eq!(mark(&scene), Rect::new(0.0, 40.0, 80.0, 40.0));

    is_right.set(true);
    flush(&mut scene);
    assert_eq!(mark(&scene), Rect::new(0.0, 40.0, 80.0, 40.0));
    let cut = |scene: &Scene| boxes(scene, MARK)[0].0.placement().clip_rect();
    assert_eq!(cut(&scene), None, "it is over the other list");
    settle(&mut scene);
    assert_eq!(mark(&scene), Rect::new(150.0, 30.0, 80.0, 40.0));
    assert_eq!(cut(&scene), Some(Rect::new(150.0, 0.0, 150.0, 100.0)));
}

#[test]
fn the_element_in_front_shows_however_late_the_others_came() {
    let has_small = signal(false);
    let is_open = signal(true);
    let small = move || marked(60.0, 40.0);
    let viewer = move || {
        column()
            .fill()
            .child(marked(300.0, 200.0))
            .transition(Transition::fade())
    };
    let root = column()
        .fill()
        .child(row().height(100.0).shrink(0.0))
        .child(show(move || has_small.get(), small))
        .child(over(show(move || is_open.get(), viewer)));
    let mut scene = open(root);
    assert_eq!(mark(&scene), LARGE);
    has_small.set(true);
    flush(&mut scene);
    assert_eq!(mark(&scene), LARGE);
    assert!(!animation::needs_frames(), "nothing moves");

    is_open.set(false);
    pass(&mut scene, 0.0);
    pass(&mut scene, 0.1);
    let shown = mark(&scene);
    assert!((61.0..299.0).contains(&shown.w), "it goes back: {shown:?}");
    settle(&mut scene);
    assert_eq!(mark(&scene), SMALL);
}

#[test]
fn an_element_that_comes_as_another_leaves_is_behind_those_in_front_of_it() {
    let (has_first, is_open) = (signal(false), signal(true));
    let viewer = || {
        let photo = column().fill().child(marked(300.0, 200.0));
        photo.transition(Transition::fade())
    };
    let root = column()
        .fill()
        .child(show(move || has_first.get(), || marked(60.0, 40.0)))
        .child(marked(80.0, 40.0))
        .child(over(show(move || is_open.get(), viewer)));
    let mut scene = open(root);
    is_open.set(false);
    pass(&mut scene, 0.05);
    has_first.set(true);
    settle(&mut scene);
    assert_eq!(mark(&scene).w, 80.0);
}

#[test]
fn an_element_whose_origin_is_gone_leaves_with_its_screen() {
    let has_small = signal(true);
    let nav = Stack::new(0);
    let screens = stack(nav, move |screen| match screen {
        0 => show(move || has_small.get(), || marked(60.0, 40.0)),
        _ => column().fill().child(marked(300.0, 200.0)),
    });
    let mut scene = open(screens);
    nav.push(1);
    settle(&mut scene);
    has_small.set(false);
    flush(&mut scene);
    assert_eq!(mark(&scene), LARGE);

    assert!(nav.pop());
    pass(&mut scene, 0.1);
    let leaving = mark(&scene);
    assert_eq!([leaving.w, leaving.h], [LARGE.w, LARGE.h]);
    assert!(leaving.x > 20.0, "it slides away: {leaving:?}");
    settle(&mut scene);
    assert!(boxes(&scene, MARK).is_empty());
}

fn sliding(content: Element) -> Element {
    let page = column().fill().child(content);
    page.transition(Transition::still().slide([1.0, 0.0]))
}

#[test]
fn an_element_goes_on_from_the_place_of_one_that_is_gone() {
    let (has_small, is_open) = (signal(true), signal(false));
    let list = scroll()
        .fill()
        .position(signal(20.0))
        .child(row().height(120.0).shrink(0.0))
        .child(show(move || has_small.get(), || marked(60.0, 40.0)))
        .child(row().height(900.0).shrink(0.0));
    let viewer = show(move || is_open.get(), || sliding(marked(300.0, 200.0)));
    let mut scene = open(column().fill().child(list).child(over(viewer)));
    assert_eq!(mark(&scene), SMALL);
    is_open.set(true);
    pass(&mut scene, 0.0);
    pass(&mut scene, 0.05);
    let before = mark(&scene);
    has_small.set(false);
    flush(&mut scene);
    assert_eq!(mark(&scene), before);
    settle(&mut scene);
    assert_eq!(mark(&scene), LARGE);
}

#[test]
fn an_element_does_not_go_back_to_where_nothing_is() {
    let is_first = signal(true);
    let first = show(move || is_first.get(), || marked(60.0, 40.0));
    let is_open = signal(false);
    let second = show(move || is_open.get(), || sliding(marked(300.0, 200.0)));
    let mut scene = open(column().fill().child(first).child(over(second)));
    crate::batch(|| {
        is_first.set(false);
        is_open.set(true);
    });
    pass(&mut scene, 0.0);
    pass(&mut scene, 0.1);
    let coming = mark(&scene);
    assert!((61.0..299.0).contains(&coming.w), "{coming:?}");
    settle(&mut scene);
    assert_eq!(mark(&scene), LARGE);

    is_open.set(false);
    pass(&mut scene, 0.0);
    pass(&mut scene, 0.1);
    let leaving = mark(&scene);
    assert_eq!([leaving.w, leaving.h], [LARGE.w, LARGE.h]);
    assert!(leaving.x > 20.0, "it slides away: {leaving:?}");
}

#[test]
fn an_element_that_took_another_key_goes_back_to_the_one_with_it() {
    let shown = signal(0_usize);
    let is_open = signal(false);
    let thumb = |index: usize| {
        row()
            .size(50.0, 50.0)
            .background(MARK)
            .shared_element(move || index, spring())
    };
    let viewer = move || {
        row()
            .fill()
            .background(MARK)
            .shared_element(move || shown.get(), spring())
            .transition(Transition::still())
    };
    let root = column()
        .fill()
        .child(row().children((0..3).map(thumb)))
        .child(over(show(move || is_open.get(), viewer)));
    let mut scene = open(root);
    let places = |scene: &Scene| -> Vec<f32> {
        let shown = boxes(scene, MARK).into_iter();
        shown.map(|(_, rect)| rect.x + rect.w).collect()
    };
    assert_eq!(places(&scene), [50.0, 100.0, 150.0]);
    is_open.set(true);
    flush(&mut scene);
    settle(&mut scene);
    assert_eq!(places(&scene), [100.0, 150.0, 300.0], "the first is hidden");
    shown.set(2);
    flush(&mut scene);
    assert_eq!(places(&scene), [50.0, 100.0, 300.0], "at once");
    assert!(!animation::needs_frames());

    is_open.set(false);
    flush(&mut scene);
    pass(&mut scene, 0.3);
    let last = *places(&scene).last().expect("the viewer");
    assert!((151.0..250.0).contains(&last), "to the third: {last}");
    settle(&mut scene);
    assert_eq!(places(&scene), [50.0, 100.0, 150.0]);
}

#[test]
fn an_element_that_flies_back_to_a_covered_screen_is_not_left_on_its_way() {
    let nav = Stack::with_screens(0, [1, 2]);
    let slowly = Spring::new(1.0, 1.0);
    let mark = move |side: f32| {
        let mark = row().size(side, side).background(MARK);
        column().child(mark.shared_element(|| "mark", slowly))
    };
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        stack(nav, move |screen| match screen {
            0 => mark(40.0),
            2 => mark(200.0),
            _ => column(),
        })
    });
    assert!(nav.pop());
    app.play(0.1);
    app.take_back();
    nav.push(3);
    app.play(3.0);
    let shown = boxes(app.scene(), MARK).into_iter().map(|(_, place)| place);
    let shown: Vec<_> = shown.collect();
    assert!(shown.is_empty(), "{shown:?}");
}

#[test]
fn an_element_of_covered_screens_does_not_show_as_another_closes_over_them() {
    let comes_back_in_front = StackTransition::slide().enters_in_front();
    let nav = Stack::with_screens(0, [1, 2, 3]).transition(comes_back_in_front);
    let mut scene = open(stack(nav, |screen| match screen {
        0 => column().child(marked(60.0, 40.0)),
        1 => column().child(row().height(50.0)).child(marked(30.0, 30.0)),
        _ => column(),
    }));
    assert!(nav.pop());
    for step in 0..60 {
        pass(&mut scene, 1.0 / 60.0);
        let shown = boxes(&scene, MARK).into_iter().map(|(_, place)| place);
        let shown: Vec<_> = shown.collect();
        assert!(shown.is_empty(), "at step {step}: {shown:?}");
    }
    assert!(!animation::needs_frames());
}
