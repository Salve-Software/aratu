//! Animations that whoever began them can hold, and hears the end of.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use aratu_scene::Scene;

use super::RED;
use crate::host::{baking, flush};
use crate::{Curve, End, Signal, Spring, animate, animation, clock, column, mount, signal};

const FAR: f32 = 300.0;

fn flush(scene: &mut Scene) {
    flush::flush(scene, 400.0, 800.0, 1.0);
}

fn pass(scene: &mut Scene, seconds: f32) {
    animation::advance(seconds);
    flush(scene);
}

fn box_moved_by(by: Signal<f32>) -> Scene {
    let mut scene = Scene::new();
    let mark = column().size(40.0, 40.0).background(RED);
    let moved = mark.offset(move || [FAR * by.get(), 0.0]);
    mount(&mut scene, moved, 400.0, 800.0, 1.0);
    scene
}

fn place(scene: &Scene) -> f32 {
    let shown = scene
        .layers()
        .iter()
        .find(|layer| !layer.quads.rects().is_empty());
    shown.expect("the box is there").placement().offset[0]
}

fn heard() -> (Rc<RefCell<Vec<End>>>, impl Fn(End) + Clone + 'static) {
    let all = Rc::new(RefCell::new(Vec::new()));
    let adds = Rc::clone(&all);
    (all, move |end| adds.borrow_mut().push(end))
}

#[test]
fn a_time_is_given_in_seconds_or_as_a_duration() {
    let [seconds, duration, along] = [0.0; 3].map(signal);
    animate(seconds, 1.0, 0.4);
    animate(duration, 1.0, Duration::from_millis(400));
    animate(along, 1.0, (0.4, Curve::LINEAR));
    animation::advance(0.2);
    let slows_down = 1.0 - 0.5_f32.powi(3);
    for (value, half_way) in [(seconds, slows_down), (duration, slows_down), (along, 0.5)] {
        assert!((value.get() - half_way).abs() < 1e-3, "{}", value.get());
    }
    assert!(!animation::advance(0.21));
}

#[test]
fn an_animation_tells_once_how_it_ended() {
    let by = signal(0.0);
    let mut scene = box_moved_by(by);
    let (ends, hear) = heard();
    let begin = |to: f32| animate(by, to, (1.0, Curve::LINEAR)).on_end(hear.clone());

    begin(0.5);
    pass(&mut scene, 0.9);
    assert!(ends.borrow().is_empty());
    let last = begin(1.0);
    assert_eq!(*ends.borrow(), [End::Interrupted], "by another one");
    pass(&mut scene, 2.0);
    assert_eq!(*ends.borrow(), [End::Interrupted, End::Finished]);
    assert!(!last.is_running());
    last.stop();
    last.finish();
    assert_eq!(ends.take().len(), 2, "it was over");

    let back = begin(0.0);
    pass(&mut scene, 0.25);
    back.stop();
    assert_eq!((ends.take(), by.get()), (vec![End::Interrupted], 0.75));
    pass(&mut scene, 1.0);
    assert_eq!(by.get(), 0.75, "it stays where it was stopped");
    begin(0.0).finish();
    flush(&mut scene);
    assert_eq!((ends.take(), place(&scene)), (vec![End::Finished], 0.0));
}

#[test]
fn an_animation_may_begin_at_the_end_of_another() {
    let by = signal(0.0);
    let mut scene = box_moved_by(by);
    let (ends, hear) = heard();
    let there_and_back = move |end| {
        assert_eq!((end, by.get()), (End::Finished, 1.0), "it is there");
        animate(by, 0.0, (0.1, Curve::LINEAR)).on_end(hear);
    };
    animate(by, 1.0, (0.1, Curve::LINEAR)).on_end(there_and_back);
    pass(&mut scene, 0.2);
    assert!(animation::needs_frames() && ends.borrow().is_empty());
    pass(&mut scene, 0.2);
    assert_eq!((ends.take(), by.get()), (vec![End::Finished], 0.0));
}

#[test]
fn an_animation_waits_while_it_is_paused() {
    let by = signal(0.0);
    let mut scene = box_moved_by(by);
    let run = animate(by, 1.0, (1.0, Curve::LINEAR));
    pass(&mut scene, 0.25);
    run.pause();
    assert!(!animation::needs_frames() && run.is_running());
    pass(&mut scene, 5.0);
    assert_eq!(by.get(), 0.25);
    assert!(!baking::bake(&mut scene), "nothing moves");
    run.resume();
    pass(&mut scene, 0.25);
    assert_eq!((by.get(), place(&scene)), (0.5, FAR / 2.0));
}

#[test]
fn a_long_animation_is_played_in_pieces() {
    let by = signal(0.0);
    let mut scene = box_moved_by(by);
    let (ends, hear) = heard();
    let start = clock::now();
    clock::set_override(Some(start));
    animate(by, 1.0, (12.0, Curve::LINEAR)).on_end(hear);
    let (mut now, mut pieces) = (start, 0);
    while ends.borrow().is_empty() {
        assert!(baking::bake(&mut scene) && !animation::needs_frames());
        pieces += 1;
        let next = animation::next_wake();
        now = next.expect("somebody waits for the end").max(now);
        clock::set_override(Some(now));
        animation::advance_frame(1.0 / 120.0);
        flush(&mut scene);
        let part = (now - start).as_secs_f32().min(12.0) / 12.0;
        assert!((by.get() - part).abs() < 0.001, "{} at {part}", by.get());
    }
    clock::set_override(None);
    assert_eq!((pieces, ends.take()), (3, vec![End::Finished]));
    let seconds = (now - start).as_secs_f32();
    assert!((12.0..12.5).contains(&seconds), "{seconds}");
}

#[test]
fn what_follows_an_animation_comes_only_if_it_gets_there() {
    let (by, gone) = (signal(0.0), signal(0));
    let throw = move || {
        let count = move || gone.update(|gone| *gone += 1);
        animate(by, 1.0, (0.2, Curve::LINEAR)).then(count)
    };
    throw();
    animation::advance(0.1);
    by.update(|by| *by -= 0.1);
    animation::advance(0.3);
    assert_eq!(gone.get(), 0, "a finger caught it");
    throw();
    animation::advance(0.3);
    assert_eq!(gone.get(), 1);
}

#[test]
fn a_spring_goes_on_at_the_speed_of_the_finger() {
    let farthest = |speed: f32| {
        let by = signal(0.0);
        animate(by, 1.0, Spring::new(2.0, 1.0)).from_speed(speed);
        (0..120).fold(0.0_f32, |most, _| {
            animation::advance(1.0 / 120.0);
            most.max(by.get())
        })
    };
    assert!(farthest(0.0) <= 1.0);
    assert!(farthest(40.0) > 1.5, "thrown past its end");
}
