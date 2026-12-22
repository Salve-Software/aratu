//! Measures a cycle of edits to a fully mounted list.

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use aratu_reactive::{Scope, scope};
use aratu_shell::{Backend, Config, FrameSample};
use aratu_ui::{Element, Rgba, Signal, batch, row, scroll, signal, text};

const BACKGROUND: Rgba = Rgba::hex(0x0f172a);
const INK: Rgba = Rgba::hex(0xe2e8f0);
const MUTED: Rgba = Rgba::hex(0x94a3b8);
const STEPS: [&str; 7] = [
    "create", "update", "swap", "remove", "append", "replace", "clear",
];
/// Frames from one operation to the next, so that each one's frame stands alone.
const REST: u64 = 12;

#[derive(Clone)]
struct Item {
    id: u32,
    label: Signal<String>,
    owner: Scope,
}

impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.label == other.label
    }
}

fn line(item: Item) -> Element {
    let label = item.label;
    row()
        .height(28.0)
        .padding(4.0)
        .gap(8.0)
        .child(
            text(format!("{}", item.id))
                .width(60.0)
                .font_size(14.0)
                .color(MUTED),
        )
        .child(text(move || label.get()).font_size(14.0).color(INK))
}

fn screen(items: Signal<Vec<Item>>) -> Element {
    scroll()
        .fill()
        .each(move || items.get(), |item| item.id, line)
}

/// Makes `count` new items, with ids nothing had before.
fn make(next: &mut u32, count: u32) -> Vec<Item> {
    let first = *next;
    *next += count;
    (first..first + count)
        .map(|id| {
            let (owner, label) = scope(|| signal(format!("row number {id}")));
            Item { id, label, owner }
        })
        .collect()
}

fn replace(items: Signal<Vec<Item>>, mut new: Vec<Item>) {
    items.update(|list| std::mem::swap(list, &mut new));
    for item in new {
        item.owner.dispose();
    }
}

fn apply(step: usize, items: Signal<Vec<Item>>, next: &mut u32, rows: u32) {
    match STEPS[step] {
        "create" | "replace" => replace(items, make(next, rows)),
        "update" => batch(|| {
            for item in items.get().iter().step_by(10) {
                item.label.update(|label| label.push_str(" !"));
            }
        }),
        "swap" => items.update(|list| {
            let last = list.len().saturating_sub(2);
            if last > 1 {
                list.swap(1, last);
            }
        }),
        "remove" => items.update(|list| {
            if !list.is_empty() {
                list.remove(list.len() / 2).owner.dispose();
            }
        }),
        "append" => {
            let more = make(next, rows);
            items.update(|list| list.extend(more));
        }
        _ => replace(items, Vec::new()),
    }
}

fn median(mut values: Vec<Duration>) -> f64 {
    values.sort_unstable();
    values
        .get(values.len() / 2)
        .map_or(0.0, |value| value.as_secs_f64() * 1e6)
}

fn step_at(frame: u64) -> Option<usize> {
    let turn = frame.checked_sub(REST)? / REST;
    Some((turn % STEPS.len() as u64) as usize)
}

/// Runs a fixed frame budget or reports one median per edit over complete rounds.
pub fn run(rows: u32, rounds: u64, frames: Option<u64>, backend: Backend) -> ExitCode {
    let steps = STEPS.len() as u64;
    let config = Config {
        title: format!("Aratu: {rows} rows at a time"),
        size: (432.0, 900.0),
        background: BACKGROUND,
        dark_background: None,
        largest_text: 2.0,
        max_frames: Some(frames.unwrap_or(rounds * steps * REST + REST)),
        on_first_frame: None,
        backend,
    };

    let items = signal(Vec::<Item>::new());
    let spent = Rc::new(RefCell::new(vec![Vec::new(); STEPS.len()]));
    let record = Rc::clone(&spent);
    let mut next = 0;
    let driver = move |tick: aratu_shell::Tick| {
        let Some(step) = step_at(tick.frame) else {
            return true;
        };
        match tick.frame % REST {
            1 => apply(step, items, &mut next, rows),
            2 => {
                if let Some(sample) = tick.previous {
                    record.borrow_mut()[step].push(sample);
                }
            }
            _ => {}
        }
        true
    };

    let report = match aratu_ui::run_with(config, move || screen(items), driver) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("rows: {error}");
            return ExitCode::FAILURE;
        }
    };
    if frames.is_some() {
        println!("{}", report.to_json());
        return ExitCode::SUCCESS;
    }
    let spent = spent.borrow();
    if spent.iter().any(|times| times.len() as u64 != rounds) {
        eprintln!("rows: incomplete sample");
        return ExitCode::FAILURE;
    }
    let mut fields = Vec::new();
    for (step, samples) in STEPS.iter().zip(spent.iter()) {
        let stage = |read: fn(&FrameSample) -> Duration| median(samples.iter().map(read).collect());
        fields.push(format!("\"{step}_us\":{:.1}", stage(FrameSample::work)));
        fields.push(format!("\"{step}_update_us\":{:.1}", stage(|s| s.update)));
        fields.push(format!("\"{step}_upload_us\":{:.1}", stage(|s| s.upload)));
        fields.push(format!("\"{step}_encode_us\":{:.1}", stage(|s| s.encode)));
        fields.push(format!("\"{step}_present_us\":{:.1}", stage(|s| s.present)));
    }
    println!(
        "{{\"rows\":{},\"rounds\":{},{}}}",
        rows,
        rounds,
        fields.join(",")
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removal_releases_only_the_middle_label() {
        let items = signal(make(&mut 0, 3));
        let before = items.get();
        apply(3, items, &mut 3, 3);
        assert_eq!(
            before
                .iter()
                .map(|item| item.label.is_alive())
                .collect::<Vec<_>>(),
            [true, false, true]
        );
    }

    #[test]
    fn replacement_releases_all_previous_labels() {
        let items = signal(make(&mut 0, 2));
        let before = items.get();
        apply(5, items, &mut 2, 2);
        assert!(before.iter().all(|item| !item.label.is_alive()));
        assert!(items.get().iter().all(|item| item.label.is_alive()));
    }

    #[test]
    fn each_step_runs_once_per_round() {
        let mut counts = [0; STEPS.len()];
        for frame in 0..REST * (1 + 5 * STEPS.len() as u64) {
            let Some(step) = step_at(frame) else { continue };
            if frame % REST == 1 {
                counts[step] += 1;
            }
        }
        assert_eq!(counts, [5; STEPS.len()]);
    }
}
