//! What a tape costs in each frame.

use std::time::Instant;

use aratu_shell::driver::Driver;
use aratu_shell::{Appearance, Insets, Tick, View, Waker};

use super::*;
use crate::screen::ScreenApp;
use crate::{Config, Rgba, list, record_session_with, root, show, tape};

fn rows() -> Result<(), Error> {
    run(Config::default(), || {
        let item = |index: crate::Signal<usize>| {
            let title = text(move || format!("Row {}", index.get()));
            let under = text(move || format!("What is under it, {}", index.get() * 7));
            let mark = row().size(24.0, 24.0).radius(12.0).background(Rgba::BLACK);
            let some = show(
                move || index.get().is_multiple_of(5),
                || row().size(8.0, 8.0),
            );
            let words = column().child(title).child(under);
            row()
                .padding(8.0)
                .gap(8.0)
                .child(mark)
                .child(words)
                .child(some)
        };
        list(100_000, 60.0, item).fill()
    })
}

#[test]
#[ignore = "measures"]
fn what_a_tape_costs_in_a_frame() {
    let view = View {
        width: 390.0,
        height: 844.0,
        scale: 3.0,
        safe_area: Insets::default(),
        bottom_bar: 0.0,
        appearance: Appearance::Light,
        text_scale: 1.0,
        drawn_ahead: [0.0; 2],
    };
    for round in 0..6 {
        let is_taped = round % 2 == 1;
        let bytes = std::rc::Rc::new(std::cell::Cell::new(0));
        if is_taped {
            let count = std::rc::Rc::clone(&bytes);
            record_session_with(move |told| count.set(count.get() + told.len()));
        }
        let (config, build) = root::opened_by(rows).expect("an app");
        let app = ScreenApp::new(build, config.font, (|_| false) as fn(Tick) -> bool);
        let mut app = Driver::new(app, view, Waker::new(|| {}));
        let mut times = Vec::new();
        for _ in 0..3_000 {
            let began = Instant::now();
            app.input(Input::Scroll {
                x: 100.0,
                y: 400.0,
                dx: 0.0,
                dy: -40.0,
            });
            app.frame();
            times.push(began.elapsed().as_nanos() as f64 / 1_000.0);
        }
        times.sort_by(f64::total_cmp);
        let (median, late) = (times[times.len() / 2], times[times.len() * 99 / 100]);
        println!(
            "taped {is_taped}: median {median:.1} µs, 99% {late:.1} µs, {} bytes",
            bytes.get()
        );
        tape::stop();
        app.end();
    }
}
