use std::hint::black_box;
use std::time::Instant;

use super::calls::{From, as_data};
use super::samples;

type Sample = fn(u64) -> u64;

const CALLS: u32 = 1_000_000;

fn microseconds(work: impl Fn()) -> f64 {
    let mut all: Vec<f64> = (0..41)
        .map(|_| {
            let began = Instant::now();
            work();
            began.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    all.sort_by(f64::total_cmp);
    all[10]
}

#[inline(never)]
fn one_more(value: u64) -> u64 {
    value.wrapping_add(1)
}

fn tell(name: &str, unit: &str, [native, as_data]: [f64; 2]) {
    let times = as_data / native;
    println!(
        "{name:10} {native:8.1} {unit} on the processor, {as_data:8.1} as data: {times:4.1} times"
    );
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-interpreter time_ -- --ignored --nocapture"]
fn time_functions_as_data() {
    let all: [(&str, Sample); 7] = [
        ("numbers", samples::numbers),
        ("sorting", samples::sorting),
        ("rows", samples::rows),
        ("texts", samples::texts),
        ("maps", samples::maps),
        ("floats", samples::floats),
        ("recursion", samples::recursion),
    ];
    for (name, sample) in all {
        let both = [sample, as_data(sample, From::TheProgram)];
        let times = both.map(|sample| {
            microseconds(|| {
                black_box(sample(black_box(77)));
            })
        });
        tell(name, "us", times);
    }
    let both = [one_more, as_data(one_more, From::TheProgram)];
    let times = both.map(|sample| {
        let began = Instant::now();
        let sum = (0..CALLS).fold(0, |sum, _| black_box(sample)(sum));
        black_box(sum);
        began.elapsed().as_secs_f64() * 1e9 / f64::from(CALLS)
    });
    tell("a call", "ns", times);
}
