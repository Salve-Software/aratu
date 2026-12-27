use super::{BLUE, RED, alone, calm, dot, drawn, opacity, open, place};
use crate::{
    Element, Headless, Signal, Spring, Transition, column, list, list_of, row, show, signal,
};

const FRAME: f64 = 1.0 / 60.0;
const BOUNCY: Spring = Spring::new(3.0, 0.4);

fn below() -> Element {
    row().size(20.0, 30.0).shrink(0.0).background(BLUE)
}

fn page(is_shown: Signal<bool>, content: impl Fn() -> Element + Clone + 'static) -> Element {
    let content = show(move || is_shown.get(), content);
    alone(content).child(below())
}

// Every frame until nothing moves.
fn watch(app: &mut Headless, mut each: impl FnMut(&Headless)) {
    each(app);
    for _ in 0..200 {
        app.advance(FRAME);
        each(app);
        if !app.is_moving() {
            return;
        }
    }
    panic!("it moves for too long");
}

#[test]
fn what_slides_or_grows_fades_in_its_place() {
    let looks = [
        Transition::fade().offset([0.0, 60.0]).spring(BOUNCY),
        Transition::still().slide([1.0, 0.0]),
        Transition::fade().scale(0.5),
        Transition::still().scale(0.0).offset([9.0, 9.0]),
    ];
    for look in looks {
        let is_shown = signal(false);
        let mut app = calm(move || page(is_shown, move || dot().transition(look)));
        for (shown, last) in [(true, 1.0), (false, 0.0)] {
            is_shown.set(shown);
            let mut seen = Vec::new();
            watch(&mut app, |app| {
                for (place, opacity) in drawn(app, RED) {
                    assert_eq!(place, [0.0, 0.0, 20.0, 20.0], "it moves nowhere");
                    seen.push(opacity);
                }
            });
            let halfway = seen.iter().filter(|seen| (0.1..0.9).contains(*seen));
            assert!(halfway.count() > 3, "{seen:?}");
            let steps = seen.windows(2).map(|pair| (pair[1] - pair[0]).abs());
            assert!(steps.fold(0.0, f32::max) < 0.4, "no flash: {seen:?}");
            assert!((seen[seen.len() - 1] - last).abs() < 0.05, "{seen:?}");
        }
        assert_eq!(drawn(&app, RED), []);
    }
}

#[test]
fn a_fade_that_the_app_wrote_is_as_it_was() {
    let is_shown = signal(false);
    let look = Transition::fade().opacity(0.4);
    let mut app = calm(move || page(is_shown, move || dot().transition(look)));
    is_shown.set(true);
    app.advance(0.0);
    app.advance(FRAME);
    assert!((0.4..0.6).contains(&opacity(&app, RED)), "from its opacity");
}

#[test]
fn what_folds_makes_room_at_once_and_is_gone_at_once() {
    let is_shown = signal(false);
    let mut app = calm(move || {
        let row = move || dot().folding(BOUNCY);
        let rest = below().animate_layout(BOUNCY);
        alone(show(move || is_shown.get(), row)).child(rest)
    });
    is_shown.set(true);
    app.advance(FRAME);
    assert_eq!(place(&app, BLUE)[1], 20.0, "the ones below made room");
    assert_eq!(place(&app, RED), [0.0, 0.0, 20.0, 20.0]);
    assert!(opacity(&app, RED) < 0.5, "and it fades in there");
    app.settle();
    assert_eq!(opacity(&app, RED), 1.0);

    is_shown.set(false);
    app.advance(FRAME);
    assert_eq!((drawn(&app, RED), place(&app, BLUE)[1]), (vec![], 0.0));
    assert!(!app.is_moving());
}

#[test]
fn content_that_stands_still_as_it_leaves_is_gone_at_once() {
    let is_shown = signal(true);
    let mut app = calm(move || page(is_shown, || dot().transition(Transition::still())));
    is_shown.set(false);
    app.advance(FRAME);
    assert_eq!(drawn(&app, RED), [], "its box closed without it");
}

#[test]
fn an_essential_transition_moves() {
    let is_shown = signal(false);
    let rise = Transition::still().offset([0.0, 60.0]).essential();
    let mut app = calm(move || page(is_shown, move || dot().transition(rise)));
    for (shown, opacity_then) in [(true, 1.0), (false, 1.0)] {
        is_shown.set(shown);
        app.advance(0.1);
        let [_, down, ..] = place(&app, RED);
        assert!((1.0..59.0).contains(&down), "{down}");
        assert_eq!(opacity(&app, RED), opacity_then);
        app.settle();
    }
    assert_eq!(drawn(&app, RED), []);
}

#[test]
fn what_layout_moves_is_in_its_place_at_once() {
    let (above, wide) = (signal(20.0), signal(30.0));
    let mut app = calm(move || {
        let spacer = row().shrink(0.0).height(move || above.get());
        let moved = row().height(20.0).width(move || wide.get()).background(RED);
        alone(spacer).child(moved.shrink(0.0).animate_layout(BOUNCY))
    });
    above.set(120.0);
    wide.set(90.0);
    app.advance(FRAME);
    assert_eq!(place(&app, RED), [0.0, 120.0, 90.0, 20.0]);
    assert!(!app.is_moving() && !app.needs_frames());
}

#[test]
fn rows_that_change_places_are_there_at_once() {
    let rows = signal(vec![1, 2, 3, 4]);
    let mut app = calm(move || {
        let row = |item: Signal<i32>| {
            let color = move || if item.get() == 1 { RED } else { BLUE };
            row().height(50.0).background(color).folding(BOUNCY)
        };
        list_of(rows, |item| *item, row).fill()
    });
    assert_eq!(place(&app, RED)[1], 0.0);
    rows.set(vec![3, 2, 1, 4]);
    app.advance(FRAME);
    assert_eq!(place(&app, RED)[1], 100.0);
    rows.set(vec![2, 1, 4]);
    app.advance(FRAME);
    assert_eq!((place(&app, RED)[1], drawn(&app, BLUE).len()), (50.0, 2));
    assert!(!app.is_moving());
}

#[test]
fn a_list_whose_end_goes_comes_to_its_new_end_at_once() {
    let (count, position) = (signal(40), signal(0.0));
    let mut app = calm(move || {
        let rows = list(
            move || count.get(),
            50.0,
            |_| row().height(50.0).background(BLUE).animate_layout(BOUNCY),
        );
        rows.fill().position(position)
    });
    position.set(1_600.0);
    app.advance(FRAME);
    count.set(20);
    app.advance(FRAME);
    let lowest = drawn(&app, BLUE)
        .into_iter()
        .map(|(place, _)| place[1] + place[3]);
    assert_eq!(lowest.fold(0.0, f32::max), 400.0);
    assert!(!app.is_moving());
}

#[test]
fn what_was_described_before_the_user_asked_leaves_at_once_and_after_it_fades() {
    let is_shown = signal(true);
    let rise = Transition::fade().offset([0.0, 60.0]);
    let root = move || page(is_shown, move || dot().transition(rise));
    let mut app = open(aratu_shell::Preferences::NONE, root);
    app.set_reduced_motion(true);
    is_shown.set(false);
    app.advance(FRAME);
    assert_eq!(drawn(&app, RED), []);

    is_shown.set(true);
    app.settle();
    app.set_reduced_motion(false);
    is_shown.set(false);
    app.advance(0.1);
    assert_eq!(place(&app, RED)[1], 0.0, "it fades as it was described to");
    app.settle();
    is_shown.set(true);
    app.advance(0.1);
    assert!(place(&app, RED)[1] > 1.0, "the next one moves again");
}

fn tabs(selected: Signal<usize>) -> Element {
    let tab = move |index: usize| {
        let line = || dot().shared_element(|| "line", BOUNCY);
        let is_selected = move || selected.get() == index;
        column().size(100.0, 40.0).child(show(is_selected, line))
    };
    row().fill().children((0..3).map(tab))
}

#[test]
fn a_shared_element_does_not_fly() {
    let selected = signal(0);
    let mut app = calm(move || tabs(selected));
    for (tab, left) in [(2, 200.0), (1, 100.0)] {
        selected.set(tab);
        app.advance(FRAME);
        assert_eq!(place(&app, RED)[0], left);
        assert!(!app.is_moving());
    }

    app.set_reduced_motion(false);
    selected.set(0);
    app.advance(0.05);
    let on_its_way = place(&app, RED)[0];
    assert!((1.0..99.0).contains(&on_its_way), "{on_its_way}");
    app.set_reduced_motion(true);
    assert_eq!(place(&app, RED)[0], 0.0, "it was in flight");
    assert!(!app.is_moving());
}
