//! Measures edits to a mounted list: creating, updating, moving and removing its rows.

mod edits;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use aratu_shell::FrameSample;
use aratu_ui::{Config, Element, Error, Rgba, Signal, Tick, row, scroll, text};
use support::{Arguments, fail};

use edits::{Edit, Item, Items};

const USAGE: &str = "\
  --rows N         rows created at a time (default 1000)
  --rounds N       times that each edit runs (default 5)
  --frames N       report frame times over N frames, instead of the cost of each edit";

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const TEXT_COLOR: Rgba = Rgba::hex(0xe2e8f0);
const MUTED_COLOR: Rgba = Rgba::hex(0x94a3b8);

const FRAMES_PER_EDIT: u64 = 12;

type Samples = [Vec<FrameSample>; Edit::ALL.len()];
type Stage = fn(&FrameSample) -> Duration;

fn main() -> Result<(), Error> {
    let mut arguments = Arguments::from_env();
    let rows: u32 = arguments.option("--rows").unwrap_or(1_000);
    let rounds: u64 = arguments.option("--rounds").unwrap_or(5);
    let options = arguments.finish(USAGE);
    if rows == 0 || rounds == 0 {
        fail("--rows and --rounds must be positive");
    }

    let items = Items::new();
    let samples = Rc::new(RefCell::new(Samples::default()));
    let on_frame = edit_and_record(items, rows, Rc::clone(&samples));
    let edits_per_run = rounds * Edit::ALL.len() as u64;
    let config = Config {
        title: format!("Aratu: {rows} rows at a time"),
        size: (432.0, 900.0),
        background: BACKGROUND,
        max_frames: Some((edits_per_run + 1) * FRAMES_PER_EDIT),
        ..Config::default()
    };
    options.run_with(config, move || screen(items.list()), on_frame)?;
    if options.frames.is_none() {
        print_costs(rows, rounds, &samples.borrow());
    }
    Ok(())
}

fn item_row(item: &Item) -> Element {
    let label = item.label;
    let id = text(item.id.to_string())
        .width(60.0)
        .font_size(14.0)
        .color(MUTED_COLOR);
    row()
        .height(28.0)
        .padding(4.0)
        .gap(8.0)
        .child(id)
        .child(text(move || label.get()).font_size(14.0).color(TEXT_COLOR))
}

fn screen(items: Signal<Vec<Item>>) -> Element {
    scroll()
        .fill()
        .each(move || items.get(), |item| item.id, |item| item_row(&item))
}

fn edit_index(frame: u64) -> Option<usize> {
    let slot = frame.checked_sub(FRAMES_PER_EDIT)? / FRAMES_PER_EDIT;
    Some((slot % Edit::ALL.len() as u64) as usize)
}

fn edit_and_record(
    items: Items,
    rows: u32,
    samples: Rc<RefCell<Samples>>,
) -> impl FnMut(Tick) -> bool {
    move |tick| {
        let Some(index) = edit_index(tick.frame) else {
            return true;
        };
        match (tick.frame % FRAMES_PER_EDIT, tick.previous) {
            (1, _) => items.apply(Edit::ALL[index], rows),
            (2, Some(sample)) => samples.borrow_mut()[index].push(sample),
            _ => {}
        }
        true
    }
}

fn median_micros(samples: &[FrameSample], stage: Stage) -> f64 {
    let mut durations: Vec<Duration> = samples.iter().map(stage).collect();
    durations.sort_unstable();
    let median = durations.get(durations.len() / 2);
    median.map_or(0.0, |duration| duration.as_secs_f64() * 1e6)
}

fn print_costs(rows: u32, rounds: u64, samples: &Samples) {
    let stages: [(&str, Stage); 5] = [
        ("", FrameSample::work),
        ("_update", |sample| sample.update),
        ("_upload", |sample| sample.upload),
        ("_encode", |sample| sample.encode),
        ("_present", |sample| sample.present),
    ];
    let mut fields = vec![format!("\"rows\":{rows}"), format!("\"rounds\":{rounds}")];
    for (edit, samples) in Edit::ALL.iter().zip(samples) {
        for (stage, duration) in stages {
            let median = median_micros(samples, duration);
            fields.push(format!("\"{}{stage}_us\":{median:.1}", edit.name()));
        }
    }
    println!("{{{}}}", fields.join(","));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_edit_runs_once_per_round() {
        let rounds = 5;
        let mut counts = [0; Edit::ALL.len()];
        for frame in 0..FRAMES_PER_EDIT * (1 + rounds * Edit::ALL.len() as u64) {
            if let Some(index) = edit_index(frame)
                && frame % FRAMES_PER_EDIT == 1
            {
                counts[index] += 1;
            }
        }
        assert_eq!(counts, [rounds; Edit::ALL.len()]);
    }
}
