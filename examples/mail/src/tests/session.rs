//! What somebody does in real time, recorded and played again.

use std::env;
use std::time::Duration;

use aratu::{Input, Pointer, Replay, tape_live};
use support::Arguments;

use crate::run;

const SIZE: [f32; 2] = [390.0, 844.0];
const POINTER: Pointer = Pointer::Touch(1);
const CALLS_BETWEEN_PICTURES: usize = 20;

struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end
    }

    fn place(&mut self) -> [f32; 2] {
        SIZE.map(|side| self.below(side as usize) as f32)
    }
}

// Taps, throws of the list and pages that are drawn back from the edge.
fn touches(random: &mut Random, length: Duration) -> Vec<(Duration, Input)> {
    let (mut script, mut at) = (Vec::new(), Duration::from_millis(300));
    while at + Duration::from_millis(700) < length {
        let [x, y] = random.place();
        let ([x, y], to, steps) = match random.below(4) {
            0 | 1 => ([x, y], [x, y], 1),
            2 => ([x, y], [x, random.place()[1]], 6 + random.below(20)),
            _ => ([4.0, y], [330.0, y], 6 + random.below(20)),
        };
        let pointer = POINTER;
        script.push((at, Input::Down { x, y, pointer }));
        for step in 1..=steps {
            at += Duration::from_micros(8_333);
            let part = step as f32 / steps as f32;
            let [x, y] = [x + (to[0] - x) * part, y + (to[1] - y) * part];
            script.push((at, Input::Move { x, y, pointer }));
        }
        at += Duration::from_millis(4);
        let [x, y] = to;
        script.push((at, Input::Up { x, y, pointer }));
        at += Duration::from_millis(60 + random.below(600) as u64);
    }
    script
}

fn number_of(name: &str) -> Option<u64> {
    env::var(name).ok()?.parse().ok()
}

fn app() -> Result<(), aratu::Error> {
    run(Arguments::from_script(None))
}

fn pictures_of(tape: &[u8]) -> Vec<Vec<u8>> {
    let mut replay = Replay::of(tape, app).expect("a session");
    let (mut pictures, mut calls) = (Vec::new(), 0);
    while replay.step() {
        calls += 1;
        if calls % CALLS_BETWEEN_PICTURES == 0 {
            pictures.push(replay.picture().pixels().to_vec());
        }
    }
    assert_eq!(replay.difference(), None);
    pictures
}

#[test]
fn a_session_is_played_again_to_the_pixel() {
    let length = Duration::from_secs(number_of("SECONDS").unwrap_or(3));
    let script = touches(&mut Random(number_of("SEED").unwrap_or(77)), length);
    let tape = tape_live(SIZE, script, length, app).tape;
    let first = pictures_of(&tape);
    assert!(first.len() > 2);
    for round in 1..number_of("ROUNDS").unwrap_or(3) {
        assert!(pictures_of(&tape) == first, "round {round}");
    }
}
