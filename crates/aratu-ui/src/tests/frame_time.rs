//! What the last frame took, as the app itself asks for it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu_shell::Error;

use crate::{
    Config, Element, Headless, Replay, animate, effect, last_frame_time, run, signal,
    tape_live_until, text,
};

const SIZE: [f32; 2] = [300.0, 400.0];
const ENOUGH: usize = 4;

fn meter(measured: &Rc<Cell<usize>>) -> Element {
    let measured = Rc::clone(measured);
    let moving = signal(0.0);
    let times = signal(Vec::new());
    animate(moving, 1.0, 60.0);
    effect(move || {
        moving.get();
        times.update(|times| times.extend(last_frame_time()));
        measured.set(times.with(Vec::len));
    });
    text(move || times.with(|times| format!("{times:?}")))
}

fn meter_app(measured: &Rc<Cell<usize>>) -> Result<(), Error> {
    let measured = Rc::clone(measured);
    run(Config::default(), move || meter(&measured))
}

#[test]
fn an_app_reads_what_its_last_frame_took_and_its_session_has_the_same() {
    let measured = Rc::new(Cell::new(0));
    let has_enough = || measured.get() >= ENOUGH;
    let lived = tape_live_until(SIZE, has_enough, || meter_app(&measured));
    let count = measured.get();
    assert!(count >= ENOUGH, "{count} frames said what they took");
    assert!(!lived.read[0].contains("0ns"), "{:?}", lived.read);

    let in_session = Rc::clone(&measured);
    let mut replay = Replay::of(&lived.tape, move || meter_app(&in_session)).expect("a tape");
    replay.play();
    assert_eq!(replay.difference(), None);
    assert_eq!(replay.read(), [lived.read[0].trim()]);
}

#[test]
fn a_test_has_no_last_frame() {
    let measured = Rc::default();
    let mut app = Headless::new(SIZE[0], SIZE[1], 1.0, || meter(&measured));
    app.advance(1.0);
    assert_eq!(measured.get(), 0);
    assert_eq!(last_frame_time(), None::<Duration>);
}
