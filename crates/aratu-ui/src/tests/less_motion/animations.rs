use super::{BLUE, LESS, RED, alone, calm, dot, opacity, open, place};
use crate::{
    Curve, End, Rgba, Signal, Spring, animate, canvas, column, effect, memo, repeat, row, show,
    signal, spring, spring_from, sprung, stop_animation, text,
};

const BOUNCY: Spring = Spring::new(3.0, 0.3);
const FRAME: f64 = 1.0 / 60.0;

fn turned_off() -> aratu_shell::Preferences {
    aratu_shell::Preferences::NONE
}

#[test]
fn what_moves_is_there_at_once_and_whoever_waits_hears_of_it() {
    let (by, ended) = (signal(0.0), signal(Vec::new()));
    let mut app = calm(move || alone(dot().offset(move || [by.get(), 0.0])));
    let note =
        move |what: &'static str| move |end: End| ended.update(|ended| ended.push((what, end)));
    animate(by, 100.0, BOUNCY).on_end(note("a spring"));
    app.advance(FRAME);
    assert_eq!(place(&app, RED)[0], 100.0, "in the first frame");
    animate(by, 40.0, (0.4, Curve::LINEAR)).on_end(note("a curve"));
    app.advance(FRAME);
    assert_eq!((place(&app, RED)[0], by.get()), (40.0, 40.0));
    let both = [("a spring", End::Finished), ("a curve", End::Finished)];
    assert_eq!(ended.get(), both);
    assert!(!app.is_moving() && !app.needs_frames());
}

#[test]
fn what_grows_or_turns_or_changes_the_layout_is_there_at_once() {
    let [grown, turned, wide] = [(); 3].map(|()| signal(0.0));
    let mut app = calm(move || {
        column()
            .align(crate::Align::Start)
            .child(dot().scale(move || 1.0 + grown.get()))
            .child(dot().rotation(move || turned.get()).background(BLUE))
            .child(row().height(10.0).width(move || wide.get()))
            .child(text(move || format!("{:.0} m", wide.get())))
    });
    for signal in [grown, turned, wide] {
        spring(signal, 1.0, BOUNCY);
    }
    app.advance(FRAME);
    assert_eq!(place(&app, RED)[2], 40.0);
    assert_eq!([grown, turned, wide].map(Signal::get), [1.0; 3]);
    assert!(app.find("1 m").is_some());
}

#[test]
fn what_fades_or_changes_its_color_takes_the_time_that_it_takes() {
    let halfway = |preferences| {
        let (shown, lit) = (signal(0.0), signal(0.0));
        let mut app = open(preferences, move || {
            let light = move || Rgba::rgb(0, 0, (255.0 * lit.get()) as u8);
            let card = row().size(9.0, 9.0).background(light);
            alone(dot().opacity(move || shown.get())).child(card)
        });
        animate(shown, 1.0, 0.4);
        spring(lit, 1.0, Spring::new(3.0, 1.0));
        app.advance(0.1);
        (opacity(&app, RED), lit.get())
    };
    let (seen, lit) = halfway(LESS);
    assert!((0.2..0.9).contains(&seen) && (0.2..0.9).contains(&lit));
    assert_eq!((seen, lit), halfway(turned_off()));
}

#[test]
fn a_look_that_moves_and_fades_does_neither_by_steps() {
    let shown = signal(0.0);
    let mut app = calm(move || {
        let look = dot().opacity(move || shown.get());
        alone(look.offset(move || [0.0, 50.0 * (1.0 - shown.get())]))
    });
    animate(shown, 1.0, 0.3);
    app.advance(FRAME);
    assert_eq!((place(&app, RED)[1], opacity(&app, RED)), (0.0, 1.0));
}

#[test]
fn what_tells_the_time_takes_it() {
    let [held, story, unseen] = [(); 3].map(|()| signal(0.0_f32));
    let is_over = signal(0);
    let mut app = calm(move || {
        let bar = dot().scale(move || held.get().max(0.01));
        let line = row().height(2.0).width(move || 100.0 * story.get());
        alone(bar).child(line)
    });
    animate(held, 1.0, (1.0, Curve::LINEAR));
    animate(story, 1.0, (4.0, Curve::LINEAR));
    animate(unseen, 1.0, (0.5, Curve::LINEAR)).then(move || is_over.set(1));
    app.advance(0.25);
    assert!((held.get() - 0.25).abs() < 0.01, "{}", held.get());
    assert!((story.get() - 0.0625).abs() < 0.01, "{}", story.get());
    assert_eq!(is_over.get(), 0, "nobody sees it: it is a clock");
    app.advance(0.3);
    assert_eq!(is_over.get(), 1);
}

#[test]
fn an_animation_that_begins_before_what_it_moves_is_judged_with_it() {
    let (by, is_there) = (signal(0.0), signal(false));
    let mut app = calm(move || {
        let moved = move || dot().offset(move || [by.get(), 0.0]);
        column().child(show(move || is_there.get(), moved))
    });
    animate(by, 100.0, 0.5);
    app.advance(0.1);
    assert!(by.get() > 0.0 && by.get() < 100.0, "nothing moves by it");
    is_there.set(true);
    app.advance(FRAME);
    assert_eq!(place(&app, RED)[0], 100.0);
}

#[test]
fn a_memo_alone_counts_as_what_moves_and_beside_an_effect_does_not() {
    let (by, shown) = (signal(0.0), signal(0.0));
    let doubled = memo(move || 2.0 * by.get());
    let is_shown = memo(move || shown.get() > 0.0);
    let mut app = calm(move || {
        effect(move || is_shown.get());
        let moved = dot().offset(move || [doubled.get(), 0.0]);
        alone(moved.opacity(move || shown.get()))
    });
    animate(by, 50.0, 0.3);
    animate(shown, 1.0, 0.3);
    app.advance(0.1);
    assert_eq!(place(&app, RED)[0], 100.0);
    assert!((0.1..0.99).contains(&opacity(&app, RED)));
}

#[test]
fn what_a_finger_threw_goes_on_and_does_not_bounce() {
    let by = signal(0.0);
    let mut app = calm(move || alone(dot().offset(move || [by.get(), 0.0])));
    spring_from(by, 100.0, 400.0, BOUNCY);
    let mut before = 0.0;
    for _ in 0..12 {
        app.advance(FRAME);
        let now = place(&app, RED)[0];
        assert!(now > before && now < 100.0, "{now} after {before}");
        before = now;
    }
    spring(by, 60.0, BOUNCY);
    app.advance(FRAME);
    assert_ne!(by.get(), 60.0, "another takes over from the finger's");
    app.settle();
    assert_eq!(by.get(), 60.0);
    spring(by, 0.0, BOUNCY);
    app.advance(FRAME);
    assert_eq!(by.get(), 0.0, "the finger is long gone");
}

#[test]
fn an_app_can_say_that_a_motion_is_essential() {
    let (by, turns) = (signal(0.0), signal(0.0));
    let mut app = calm(move || {
        let moved = dot().offset(move || [by.get(), turns.get()]);
        alone(moved)
    });
    animate(by, 100.0, (0.4, Curve::LINEAR)).essential();
    repeat(turns, 100.0, 0.4).essential();
    app.advance(0.1);
    let [across, down, ..] = place(&app, RED);
    assert!((across - 25.0).abs() < 1.0 && (down - 25.0).abs() < 1.0);
}

#[test]
fn a_loop_that_moves_rests_where_it_begins_and_what_says_that_it_loads_turns() {
    let [slides, turns, fades, drawn] = [(); 4].map(|()| signal(0.0));
    let mut app = calm(move || {
        let game = canvas(move |canvas| {
            canvas.text(format!("{:.0}", drawn.get()), [0.0; 2], 9.0, RED);
        });
        column()
            .child(dot().offset(move || [slides.get(), 0.0]))
            .child(dot().rotation(move || turns.get()))
            .child(dot().opacity(move || 1.0 - fades.get()))
            .child(game.size(50.0, 50.0))
    });
    let all = [slides, turns, fades, drawn];
    let loops = all.map(|signal| repeat(signal, 1.0, 1.0));
    app.advance(0.25);
    let now = all.map(Signal::get);
    assert_eq!(now[0], 0.0);
    assert!(
        now[1..].iter().all(|turn| (turn - 0.25).abs() < 0.02),
        "{now:?}"
    );
    assert!(loops[0].is_running(), "it is there still");

    app.set_reduced_motion(false);
    app.advance(0.25);
    assert!((slides.get() - 0.25).abs() < 0.02, "it goes on");
    app.set_reduced_motion(true);
    app.advance(0.25);
    assert_eq!(slides.get(), 0.0, "and rests again");
    assert!(stop_animation(slides));
}

fn breathe(size: Signal<f32>, breaths: Signal<u32>) {
    breaths.update(|breaths| *breaths += 1);
    animate(size, 1.0, 0.5).then(move || {
        animate(size, 0.0, 0.5).then(move || breathe(size, breaths));
    });
}

#[test]
fn a_loop_that_the_app_makes_by_hand_rests_too() {
    let (size, breaths) = (signal(0.0), signal(0));
    let mut app = calm(move || alone(dot().scale(move || 1.0 + size.get())));
    breathe(size, breaths);
    app.settle();
    assert_eq!(place(&app, RED)[2], 20.0, "as it began");
    let so_far = breaths.get();
    app.advance(2.0);
    assert_eq!((breaths.get(), place(&app, RED)[2]), (so_far, 20.0));
    assert!(!app.needs_frames());

    app.set_reduced_motion(false);
    app.advance(0.25);
    assert!(place(&app, RED)[2] > 20.0, "it goes on");
}

#[test]
fn a_long_chain_of_short_ones_comes_to_its_end() {
    let (letters, left) = (signal(0.0), signal(300));
    fn next(letters: Signal<f32>, left: Signal<i32>) {
        if left.get_untracked() > 0 {
            left.update(|left| *left -= 1);
            let to = letters.get_untracked() + 1.0;
            animate(letters, to, 0.05).then(move || next(letters, left));
        }
    }
    let mut app = calm(move || alone(text(move || format!("{} letters", letters.get()))));
    next(letters, left);
    app.advance(FRAME);
    assert!(app.find("300 letters").is_some());
}

#[test]
fn a_state_that_turns_into_movement_is_shown_at_once() {
    let is_open = signal(false);
    let mut app = calm(move || {
        let by = sprung(move || if is_open.get() { 80.0 } else { 0.0 }, BOUNCY);
        alone(dot().offset(move || [0.0, by.get()]))
    });
    for (open, place_now) in [(true, 80.0), (false, 0.0), (true, 80.0)] {
        is_open.set(open);
        app.advance(FRAME);
        assert_eq!(place(&app, RED)[1], place_now);
    }
}

#[test]
fn what_is_on_its_way_as_the_user_asks_for_less_is_there_at_once() {
    let (by, faded, is_over) = (signal(0.0), signal(0.0), signal(false));
    let mut app = open(turned_off(), move || {
        let moved = dot().offset(move || [by.get(), 0.0]);
        alone(moved.opacity(move || 1.0 - faded.get()))
    });
    animate(by, 100.0, 0.5).then(move || is_over.set(true));
    animate(faded, 1.0, 0.5);
    app.advance(0.1);
    let so_far = by.get();
    assert!(so_far > 0.0 && so_far < 100.0);
    app.set_reduced_motion(true);
    assert_eq!((place(&app, RED)[0], is_over.get()), (100.0, true));
    assert!((0.1..0.9).contains(&faded.get()), "it only fades");
}

#[test]
fn an_animation_that_is_held_stays_where_it_is_until_it_goes_on() {
    let by = signal(0.0);
    let mut app = calm(move || alone(dot().offset(move || [by.get(), 0.0])));
    let held = animate(by, 100.0, 0.3);
    held.pause();
    app.advance(0.1);
    assert_eq!(by.get(), 0.0);
    held.resume();
    app.advance(FRAME);
    assert_eq!((by.get(), held.is_running()), (100.0, false));
}

#[test]
fn a_value_that_the_app_sets_stays_also_beside_an_animation_that_is_judged() {
    let (by, end) = (signal(0.0), signal(None));
    let mut app = calm(move || alone(dot().offset(move || [by.get(), 0.0])));
    animate(by, 100.0, 0.3).on_end(move |how| end.set(Some(how)));
    by.set(7.0);
    app.advance(FRAME);
    assert_eq!((by.get(), end.get()), (7.0, Some(End::Interrupted)));
}
