//! What the explorer says of a canvas on which nothing is drawn.

use aratu_components::{DayLook, calendar_view};
use aratu_explorer::{Explorer, Report, Rule, is_drawn};
use aratu_ui::canvas::{Canvas, Path, canvas};
use aratu_ui::{Element, Error, Headless, Rect, Rgba, Signal, signal};

use crate::{open, page};

const SEA: Rgba = Rgba::rgb(29, 78, 87);

fn chart(values: &'static [f32]) -> Element {
    let draw = move |canvas: &mut Canvas| {
        if values.len() < 2 {
            return;
        }
        for (hour, value) in values.iter().enumerate() {
            let bar = Path::rect(Rect::new(hour as f32 * 30.0, 0.0, 20.0, *value));
            canvas.fill(&bar, SEA);
        }
    };
    canvas(draw)
        .height(120.0)
        .accessibility_label("Tides of today")
}

fn pad(points: Signal<Vec<[f32; 2]>>) -> Element {
    let draw = move |canvas: &mut Canvas| {
        for point in points.get() {
            canvas.fill(&Path::circle(point, 4.0), SEA);
        }
    };
    canvas(draw)
        .height(120.0)
        .on_touch(move |touch| points.update(|points| points.push(touch.at)))
        .accessibility_label("Signature")
}

fn told(run: impl Fn() -> Result<(), Error> + Send + Sync + 'static) -> Report {
    Explorer::new(run).seconds(60).steps(150).report()
}

fn assert_blank(run: impl Fn() -> Result<(), Error> + Send + Sync + 'static, label: &str) {
    let report = told(run);
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::NothingToSee);
    let proof = format!("assert!(aratu::explorer::is_drawn(&app, {label:?}));");
    assert!(found.test.contains(&proof), "{report}");
}

#[test]
fn a_chart_that_draws_nothing_is_told() {
    assert_blank(|| open(|| page().child(chart(&[40.0]))), "Tides of today");
    let report = told(|| open(|| page().child(chart(&[40.0, 90.0, 60.0]))));
    assert!(report.findings.is_empty(), "{report}");
}

#[test]
fn what_waits_for_a_finger_is_empty_before() {
    let report = told(|| open(|| page().child(pad(signal(Vec::new())))));
    assert!(report.findings.is_empty(), "{report}");

    let deaf = || {
        let chart = chart(&[]).on_touch(|_| ());
        page().child(chart)
    };
    assert_blank(move || open(deaf), "Tides of today");
}

#[test]
fn what_no_reader_has_a_name_for_may_be_empty() {
    let confetti = || page().child(canvas(|_| ()).height(120.0).accessibility_hidden());
    let report = told(move || open(confetti));
    assert!(report.findings.is_empty(), "{report}");
}

#[test]
fn a_month_with_nothing_on_its_days_is_fine() {
    let month = || page().child(calendar_view(|_| DayLook::plain()));
    let report = told(move || open(month));
    assert!(report.findings.is_empty(), "{report}");
}

#[test]
fn a_test_can_ask_whether_a_chart_is_drawn() {
    let drawn = |values| {
        let app = Headless::launch(move || open(move || page().child(chart(values))));
        is_drawn(&app, "Tides of today")
    };
    assert!(drawn(&[40.0, 90.0]) && !drawn(&[40.0]));
}
