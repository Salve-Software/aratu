//! Counts the instructions that a frame takes, which are the same on each run and on any machine of a
//! kind, as its time is not. `scripts/cost.py` compares two commits with it.
//!
//!     cargo run --release -p frame-cost -- [--on nothing|surfaces|layers] [--cold] [<part of a name>|<crate>…]
//!
//! With `--cold`, on a Mac, it counts cycles, and each frame finds nothing in the caches, as after a rest.

mod cases;
mod counter;
mod features;
mod painter;
mod system;

use std::process::ExitCode;
use std::sync::atomic::Ordering;

use cases::{CASES, Case};
use features::{CHARTS, MAPS, STYLED_TEXTS};
use system::System;

const OF_CRATES: [(&str, &[Case]); 4] = [
    ("aratu-ui", CASES),
    ("aratu-charts", CHARTS),
    ("aratu-maps", MAPS),
    ("aratu-writing", STYLED_TEXTS),
];

fn main() -> ExitCode {
    let mut wanted: Vec<String> = std::env::args().skip(1).collect();
    let system = wanted.iter().position(|word| word == "--on").map(|at| {
        let words: Vec<String> = wanted.drain(at..wanted.len().min(at + 2)).collect();
        words.get(1).and_then(|name| System::named(name))
    });
    let is_cold = wanted.iter().any(|word| word == "--cold");
    wanted.retain(|word| word != "--cold");
    counter::IS_COLD.store(is_cold, Ordering::Relaxed);
    let systems = match system {
        Some(Some(system)) => vec![system],
        Some(None) => {
            eprintln!("frame-cost: `--on` takes nothing, surfaces or, on a Mac, layers");
            return ExitCode::FAILURE;
        }
        None => System::all(),
    };
    for system in systems {
        let of_each =
            |(of, cases): (&'static str, &'static [Case])| cases.iter().map(move |case| (of, case));
        for (of, case) in OF_CRATES.into_iter().flat_map(of_each) {
            let is_wanted = |word: &String| word == of || case.name.contains(word.as_str());
            if !(wanted.is_empty() || wanted.iter().any(is_wanted)) {
                continue;
            }
            for size in case.sizes {
                let label = format!("{}\t{}\t{size}", system.name(), case.name);
                match (case.run)(system, size, &label) {
                    Some(count) => println!("{label}\t{count:.0}"),
                    None => println!("{label}\t"),
                }
            }
        }
    }
    ExitCode::SUCCESS
}
