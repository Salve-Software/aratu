//! An app shows the same among others as it does alone on a thread.

use std::thread;
use std::time::Duration;

use aratu_shell::{Input, Pointer};
use aratu_ui::{
    AppState, Curve, Element, Stack, StackTransition, after, app_state, column, on_back, saved,
    show, signal, spawn, stack, text, text_input,
};

use super::phone::{MIDDLE, Phone};

const APPS: usize = 4;
const STEPS: usize = 60;
const SEEDS: u64 = 12;

struct Random(u64);

impl Random {
    fn below(&mut self, end: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % end
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Tap(f32),
    Type(char),
    Back,
    Wake,
    Become(AppState),
}

impl Step {
    fn any(random: &mut Random) -> Self {
        match random.below(12) {
            0..5 => Self::Tap(random.below(300) as f32),
            5..7 => Self::Type(char::from(b'a' + random.below(26) as u8)),
            7..9 => Self::Back,
            9 => Self::Wake,
            10 => Self::Become(AppState::Hidden),
            _ => Self::Become(AppState::Active),
        }
    }

    fn take(self, phone: &mut Phone, at: usize) -> Vec<String> {
        match self {
            Self::Tap(y) => phone.tap_at(at, [MIDDLE[0], y]),
            Self::Type(letter) => phone.input(at, Input::Text(letter.into())),
            Self::Back => phone.input(at, Input::Back),
            Self::Wake => phone.input(at, Input::Woken),
            Self::Become(state) => phone.input(at, Input::AppState(state)),
        }
        phone.input(at, Input::Woken);
        phone.read(at)
    }
}

fn screen(name: usize, number: u32, screens: Stack<u32>) -> Element {
    let taps = saved(&format!("taps {number}"), 0);
    let (later, soon, is_open) = (signal(0), signal(0), signal(false));
    let words = signal(String::new());
    let tap = move || {
        taps.update(|taps| *taps += 1);
        after(Duration::ZERO, move || later.update(|later| *later += 1));
        spawn(async move { soon.update(|soon| *soon += 1) });
    };
    on_back(is_open, move || is_open.set(false));
    let count = move || {
        let [taps, later, soon] = [taps, later, soon].map(|count| count.get());
        format!("{name}.{number}: {taps} {later} {soon} {:?}", app_state())
    };
    column()
        .fill()
        .child(column().height(60.0).on_tap(tap).child(text(count)))
        .child(text_input(words).height(60.0))
        .child(text(words).height(30.0))
        .child(
            text("Next")
                .height(50.0)
                .on_tap(move || screens.push(number + 1)),
        )
        .child(
            text("More")
                .height(50.0)
                .on_tap(move || is_open.update(|is_open| *is_open ^= true)),
        )
        .child(show(is_open, move || {
            text(move || format!("{} in all", taps.get()))
        }))
}

fn app(name: usize) -> Element {
    let at_once = StackTransition::fade().enter(0.001, Curve::LINEAR);
    let screens = Stack::saved("screens", 0).transition(at_once);
    stack(screens, move |number| screen(name, number, screens))
}

fn alone(name: usize, steps: Vec<Step>) -> Vec<Vec<String>> {
    let run = move || {
        let mut phone = Phone::default();
        let at = phone.open(move || app(name));
        let steps = steps.into_iter();
        steps.map(|step| step.take(&mut phone, at)).collect()
    };
    thread::spawn(run).join().expect("an app that goes on")
}

#[test]
fn an_app_is_the_same_among_others_as_alone() {
    for seed in 1..=SEEDS {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut phone = Phone::default();
        let opened: Vec<usize> = (0..APPS)
            .map(|name| phone.open(move || app(name)))
            .collect();
        let mut told = vec![(Vec::new(), Vec::new()); APPS];
        for _ in 0..STEPS {
            let name = random.below(APPS as u64) as usize;
            let step = Step::any(&mut random);
            let (steps, seen) = &mut told[name];
            steps.push(step);
            seen.push(step.take(&mut phone, opened[name]));
        }
        for at in opened.into_iter().rev() {
            phone.close(at);
        }
        for (name, (steps, seen)) in told.into_iter().enumerate() {
            let same = alone(name, steps.clone());
            let differs = seen.iter().zip(&same).position(|(one, other)| one != other);
            if let Some(at) = differs {
                let (one, other) = (&seen[at], &same[at]);
                let steps = &steps[..=at];
                panic!("seed {seed}, app {name}: {one:?} is not {other:?} after {steps:?}");
            }
        }
    }
}

#[test]
fn a_finger_that_is_down_in_one_app_is_none_of_another() {
    let mut phone = Phone::default();
    let counts = [signal(0), signal(0)];
    let [first, second] = counts.map(|count| {
        phone.open(move || {
            let tap = move || count.update(|count| *count += 1);
            column().fill().on_tap(tap)
        })
    });
    let ([x, y], pointer) = (MIDDLE, Pointer::Touch(0));
    phone.input(first, Input::Down { x, y, pointer });
    phone.input(second, Input::Up { x, y, pointer });
    assert_eq!(counts.map(|count| count.get()), [0, 0]);
    phone.input(first, Input::Up { x, y, pointer });
    assert_eq!(counts.map(|count| count.get()), [1, 0]);
}
