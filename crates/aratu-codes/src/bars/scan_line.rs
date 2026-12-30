use super::candidates::Candidate;
use super::{code128, ean, itf};
use crate::scan::{Brightness, Image, Runs, offset};
use crate::{Code, CodeKind};

const STEPS_IN_PIXEL: f32 = 2.0;
// A blurred line may be read once a part of what is beside each step is taken out of it.
const SHARPENING: [f32; 3] = [0.0, 0.5, 1.2];
const FEWEST_RUNS: usize = 25;
const LEAST_QUIET_ZONE: f32 = 2.5;

pub(super) fn codes_across(image: Image, candidate: Candidate, kinds: &[CodeKind]) -> Vec<Code> {
    let line = line_across(image, candidate);
    let mut runs = Runs::of(image, &line);
    if runs.edges.len() <= FEWEST_RUNS {
        return Vec::new();
    }
    let module = narrow_run(&runs);
    for amount in SHARPENING {
        if amount > 0.0 {
            runs.read(image, &sharpened(&line, module, amount));
        }
        let quiet_zone = runs.begins_dark.then_some(0.0);
        let widths: Vec<f32> = quiet_zone.into_iter().chain(runs.lengths()).collect();
        let codes = codes_in(&widths, kinds);
        if !codes.is_empty() {
            return codes;
        }
    }
    Vec::new()
}

fn line_across(image: Image, Candidate { center, across }: Candidate) -> Vec<Brightness> {
    let size = image.size();
    let is_inside = (0..2).all(|axis| (0.0..size[axis]).contains(&center[axis]));
    if !is_inside {
        return Vec::new();
    }
    let room = |way: f32| {
        let rooms = (0..2).map(|axis| {
            let step = across[axis] * way;
            let end = if step > 0.0 { size[axis] } else { 0.0 };
            if step.abs() < 1e-3 {
                f32::MAX
            } else {
                (end - center[axis]) / step
            }
        });
        rooms.fold(f32::MAX, f32::min)
    };
    let (before, after) = (room(-1.0), room(1.0));
    let step = across.map(|side| side / STEPS_IN_PIXEL);
    let count = ((before + after) * STEPS_IN_PIXEL) as usize;
    image.along(offset(center, across, -before), step, count, 1.0)
}

fn narrow_run(runs: &Runs) -> usize {
    let mut lengths: Vec<f32> = runs.lengths().collect();
    lengths.sort_by(f32::total_cmp);
    (lengths[lengths.len() / 4].round() as usize).max(1)
}

fn sharpened(line: &[Brightness], module: usize, amount: f32) -> Vec<Brightness> {
    let last = line.len() - 1;
    let brightest = f32::from(4 * Brightness::from(u8::MAX));
    let sharpened = line.iter().enumerate().map(|(at, brightness)| {
        let here = f32::from(*brightness);
        let beside = [at.saturating_sub(module), (at + module).min(last)];
        let [before, after] = beside.map(|at| f32::from(line[at]));
        (here + amount * (2.0 * here - before - after)).clamp(0.0, brightest) as Brightness
    });
    sharpened.collect()
}

pub(super) fn codes_in(widths: &[f32], kinds: &[CodeKind]) -> Vec<Code> {
    let codes = codes_from_left(widths, kinds);
    if codes.is_empty() {
        let turned: Vec<f32> = widths.iter().rev().copied().collect();
        return codes_from_left(&turned, kinds);
    }
    codes
}

fn codes_from_left(widths: &[f32], kinds: &[CodeKind]) -> Vec<Code> {
    let mut codes = Vec::new();
    for at in (0..widths.len()).step_by(2) {
        let (quiet_zone, bars) = (widths[at], &widths[at + 1..]);
        if bars
            .first()
            .is_none_or(|bar| quiet_zone < LEAST_QUIET_ZONE * bar)
        {
            continue;
        }
        for kind in kinds {
            let text = match kind {
                CodeKind::Qr => None,
                CodeKind::Ean13 => ean::read::<13>(quiet_zone, bars),
                CodeKind::Ean8 => ean::read::<8>(quiet_zone, bars),
                CodeKind::Code128 => code128::read(quiet_zone, bars),
                CodeKind::Itf => itf::read(quiet_zone, bars),
            };
            codes.extend(text.map(|text| Code { kind: *kind, text }));
        }
    }
    codes
}
