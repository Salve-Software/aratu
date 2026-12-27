//! The bands behind the days of a month: one for each time that days in a row have the same color.

use aratu_ui::{Element, Insets, Memo, Rgba, column, memo, one_of, row, signal};

use super::WEEKS;
use super::day::{MIDDLE, ROW_HEIGHT};
use super::look::{DayLook, radius_in};

const DAYS: usize = 7;

#[derive(Clone, Copy, PartialEq)]
struct Run {
    days: usize,
    color: Option<Rgba>,
}

// Empty if no day of the month has a band.
fn weeks_of(blanks: usize, looks: &[Memo<DayLook>]) -> Vec<Vec<Run>> {
    let colors: Vec<_> = (looks.iter())
        .map(|look| look.with(|look| look.band))
        .collect();
    if colors.iter().all(Option::is_none) {
        return Vec::new();
    }
    let color_at = |at: usize| at.checked_sub(blanks).and_then(|day| *colors.get(day)?);
    let week = |week: usize| {
        let mut runs: Vec<Run> = Vec::new();
        for color in (week * DAYS..(week + 1) * DAYS).map(color_at) {
            match runs.last_mut().filter(|run| run.color == color) {
                Some(run) => run.days += 1,
                None => runs.push(Run { days: 1, color }),
            }
        }
        runs
    };
    (0..WEEKS).map(week).collect()
}

pub(super) fn bands(blanks: usize, looks: Vec<Memo<DayLook>>) -> Element {
    let size = signal([0.0; 2]);
    let around = move || {
        let width = size.get()[0] / DAYS as f32;
        let radius = radius_in(width);
        Insets {
            top: MIDDLE - radius,
            bottom: ROW_HEIGHT - MIDDLE - radius,
            ..Insets::horizontal(width / 2.0 - radius)
        }
    };
    let run = move |Run { days, color }: Run| {
        let band = color.map(|color| {
            row()
                .flex(1.0)
                .margin_edges(around)
                .radius(ROW_HEIGHT)
                .background(color)
        });
        row().flex(days as f32).children(band)
    };
    let weeks = memo(move || weeks_of(blanks, &looks));
    let shown = move |weeks: Vec<Vec<Run>>| {
        let weeks = weeks.into_iter();
        column().children(weeks.map(|runs| {
            let runs = runs.into_iter().map(run);
            row().height(ROW_HEIGHT).shrink(0.0).children(runs)
        }))
    };
    one_of(move || weeks.get(), shown)
        .measure(size)
        .accessibility_hidden()
}
