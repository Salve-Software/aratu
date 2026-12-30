use std::fmt::Write;
use std::time::Instant;

use super::*;

const TIMES: usize = 40;
const PICTURES: usize = 8;

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-codes time_ -- --ignored --nocapture"]
fn time_an_image() {
    let look = Look {
        pixels_in_module: 2.6,
        turn: 4.0,
        noise: 6.0,
        blur: 0.3,
        ..STRAIGHT
    };
    for (name, sample) in [
        ("a payment", PAYMENT),
        ("a product", PRODUCT),
        ("a bill", BILL),
    ] {
        let sample = Sample {
            size: [1_280, 720],
            ..sample
        };
        let picture = sample.picture(look, &mut Chance::new(9));
        for (kinds, which) in [(&ALL[..1], "QR"), (&ALL[1..], "bars"), (&ALL[..], "all")] {
            let began = Instant::now();
            let found: usize = (0..TIMES)
                .map(|_| read_luma(picture.luma(), kinds).len())
                .sum();
            let each = began.elapsed().as_secs_f64() * 1e3 / TIMES as f64;
            println!(
                "{name}, looking for {which}: {each:.2} ms, {} found",
                found / TIMES
            );
        }
    }
}

type Worsening = (&'static str, [f32; 6], fn(&mut Look, f32));
const WORSENING: [Worsening; 7] = [
    (
        "pixels in a module",
        [1.2, 1.5, 1.8, 2.2, 2.6, 3.0],
        |look, it| {
            look.pixels_in_module = it;
        },
    ),
    (
        "modules of blur",
        [0.4, 0.8, 1.0, 1.2, 1.4, 1.6],
        |look, it| {
            look.blur = it;
        },
    ),
    (
        "noise of 255",
        [20.0, 30.0, 45.0, 60.0, 80.0, 100.0],
        |look, it| {
            look.noise = it;
        },
    ),
    ("shadow", [0.3, 0.5, 0.6, 0.7, 0.8, 0.9], |look, it| {
        look.shadow = it;
    }),
    (
        "ink on 230",
        [100.0, 140.0, 170.0, 190.0, 200.0, 210.0],
        |look, it| {
            look.ink = it;
        },
    ),
    ("lean", [0.5, 1.0, 1.5, 2.0, 2.5, 3.0], |look, it| {
        look.lean = [it, it];
    }),
    ("lean along", [0.5, 1.0, 1.5, 2.0, 2.5, 3.0], |look, it| {
        look.lean = [it, 0.0];
    }),
];

fn share_that_is_read(sample: &Sample) -> String {
    let mut chance = Chance::new(5);
    let mut table = format!("{:?}\n", sample.kind);
    for (name, amounts, worsen) in WORSENING {
        let _ = write!(table, "  {name:20}");
        for amount in amounts {
            let mut look = Look {
                pixels_in_module: 3.0,
                noise: 6.0,
                blur: 0.3,
                ..STRAIGHT
            };
            worsen(&mut look, amount);
            let read = (0..PICTURES).filter(|_| {
                look.turn = chance.between(0.0, 360.0);
                sample.is_read(look, &mut chance)
            });
            let _ = write!(table, "{amount:>7}:{:>3}%", read.count() * 100 / PICTURES);
        }
        table.push('\n');
    }
    table
}

#[test]
#[ignore = "prints how much is read as pictures get worse, like time_an_image"]
fn time_until_nothing_is_read() {
    std::thread::scope(|scope| {
        let tables = SAMPLES.map(|sample| scope.spawn(move || share_that_is_read(&sample)));
        for table in tables {
            print!("{}", table.join().expect("no code is taken for another"));
        }
    });
}
