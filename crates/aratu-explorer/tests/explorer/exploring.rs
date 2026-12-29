//! What the explorer does with an app.

use std::time::Duration;

use aratu_components::{button, nav_bar, text_field};
use aratu_explorer::{Explorer, Finding, Phone, Report, Rule, explore};
use aratu_ui::{
    Element, Error, Insets, Role, Signal, Stack, column, list, on_cleanup, row, safe_area, saved,
    scroll, show, signal, stack, text,
};

use crate::{STAR, open, page};

type Names = Signal<Vec<&'static str>>;

// The names, one of them, and a search.
type Screen = (u8, usize);

fn screen(bar: impl Into<Element>, content: impl Into<Element>) -> Element {
    let around = || {
        let bars = Insets {
            top: 0.0,
            ..safe_area()
        };
        bars + Insets::all(16.0)
    };
    let content = scroll().flex(1.0).padding_edges(around).child(content);
    column().fill().child(bar).child(content)
}

fn harbors(remove: fn(&mut Vec<&'static str>, usize)) -> Element {
    let screens = Stack::saved("screens", (0, 0));
    let names = signal(vec!["Santos", "Paraty"]);
    stack(screens, move |(kind, at): Screen| match kind {
        0 => overview(screens, names),
        1 => harbor(screens, names, at, remove),
        _ => screen(
            nav_bar("Search"),
            text_field(signal(String::new())).label("Name"),
        ),
    })
}

fn overview(screens: Stack<Screen>, names: Names) -> Element {
    let rows = move || (0..names.with(Vec::len)).collect();
    let rows = column().gap(12.0).each_value(rows, move |at| {
        let name = move || names.with(|names| names.get(at).copied().unwrap_or_default());
        let open = move || screens.push((1, at));
        button(name).on_tap(open).into()
    });
    let search = move || screens.push((2, 0));
    let is_empty = move || names.with(Vec::is_empty);
    let none = show(is_empty, || text("No harbors yet"));
    let bar = nav_bar("Harbors").action(STAR, "Search", search);
    screen(bar, column().child(none).child(rows))
}

fn harbor(
    screens: Stack<Screen>,
    names: Names,
    at: usize,
    remove: fn(&mut Vec<&'static str>, usize),
) -> Element {
    let gone = move || {
        names.update(|names| remove(names, at));
        screens.pop();
    };
    screen(nav_bar("Harbor"), button("Remove").on_tap(gone))
}

fn good() -> Result<(), Error> {
    let remove = |names: &mut Vec<&'static str>, at: usize| {
        if at < names.len() {
            names.remove(at);
        }
    };
    open(move || harbors(remove))
}

fn panics_without_names() -> Result<(), Error> {
    let remove = |names: &mut Vec<&'static str>, at: usize| {
        names.remove(at);
        assert!(!names.is_empty(), "no names left");
    };
    open(move || harbors(remove))
}

fn low_row() -> Result<(), Error> {
    let row = || row().height(24.0).clip().child(text("Low tide at 6:40"));
    open(move || page().child(row()))
}

fn told(run: fn() -> Result<(), Error>, steps: usize) -> Report {
    Explorer::new(run).seconds(60).steps(steps).report()
}

fn rules_of(report: &Report) -> Vec<Rule> {
    let findings = report.findings.iter();
    findings.map(|found| found.finding.rule).collect()
}

fn count(text: &str, part: &str) -> usize {
    text.matches(part).count()
}

#[test]
fn a_good_app_is_used_and_nothing_is_found() {
    let report = told(good, 1_500);
    assert!(report.findings.is_empty(), "{report}");
    assert!(report.screens >= 4, "{report}");
    assert!(report.steps >= 1_000, "{report}");
    explore(good);
}

#[test]
#[should_panic(expected = "found one thing that is wrong")]
fn a_test_ends_with_what_is_wrong() {
    explore(low_row);
}

#[test]
fn what_is_meant_to_be_so_is_left_out() {
    let explorer = || Explorer::new(low_row).steps(100);
    let of_this_file = explorer().allow(Rule::CutText, "explorer/exploring.rs");
    assert!(of_this_file.report().findings.is_empty());
    let of_another = explorer().allow(Rule::CutText, "src/list.rs");
    assert_eq!(rules_of(&of_another.report()), [Rule::CutText]);
}

#[test]
fn words_that_did_not_follow_a_change_are_old() {
    fn left(is_followed: bool) -> Element {
        let count = saved("count", 0);
        let add = button("Add").on_tap(move || count.update(|count| *count += 1));
        let first = count.get();
        let words = move || {
            let now = if is_followed { count.get() } else { first };
            format!("{now} left")
        };
        page().child(text(words)).child(add)
    }
    let report = told(|| open(|| left(false)), 300);
    assert_eq!(rules_of(&report), [Rule::Warning], "{report}");
    let Finding { problem, place, .. } = &report.findings[0].finding;
    assert!(
        problem.starts_with("“0 left” is old, and is “1 left” once the app is opened again"),
        "{report}"
    );
    let file = &place.as_ref().expect("the line").file;
    assert!(file.ends_with("explorer/exploring.rs"), "{report}");
    let test = &report.findings[0].test;
    assert!(test.contains("app.tap(\"Add\");"), "{report}");
    assert!(test.contains("let before = app.read();"), "{report}");
    let report = told(|| open(|| left(true)), 300);
    assert_eq!(rules_of(&report), [], "it was read once to begin with");
}

#[test]
fn two_items_with_one_key_are_told() {
    fn one_key_for_all() -> Result<(), Error> {
        let names = || vec!["Santos", "Paraty"];
        open(move || page().each(names, |_| 0, |name| text(name)))
    }
    let report = told(one_key_for_all, 100);
    assert_eq!(rules_of(&report), [Rule::Warning], "{report}");
    let last = "(run);\n    assert_eq!(aratu::take_warnings(), []);\n}\n";
    assert!(report.findings[0].test.ends_with(last), "{report}");
}

#[test]
fn a_button_that_does_nothing_is_told() {
    let report = told(|| open(|| page().child(button("Save"))), 100);
    assert_eq!(rules_of(&report), [Rule::Warning], "{report}");
    let Finding { problem, place, .. } = &report.findings[0].finding;
    assert!(problem.contains("does nothing"), "{report}");
    let file = &place.as_ref().expect("the line").file;
    assert!(file.ends_with("explorer/exploring.rs"), "{report}");
}

#[test]
fn a_panic_is_told_with_its_line_and_the_fewest_steps_to_it() {
    let report = told(panics_without_names, 1_500);
    assert_eq!(rules_of(&report), [Rule::Panic], "{report}");
    let found = &report.findings[0];
    let test = &found.test;
    assert!(found.finding.problem.contains("no names left"), "{report}");
    let place = found.finding.place.as_ref().expect("the line");
    assert!(place.file.ends_with("explorer/exploring.rs"), "{report}");
    assert_eq!(
        (count(test, "app.tap("), count(test, "\"Remove\"")),
        (4, 2),
        "{test}"
    );
    let first = "#[test]\nfn nothing_panics() {\n    let mut app = Headless::launch(run);\n";
    assert!(test.starts_with(first), "{test}");
}

#[test]
fn the_same_seed_gives_the_same_run() {
    let told = |seed: u64| {
        let explorer = Explorer::new(panics_without_names).seconds(60);
        let mut report = explorer.steps(600).seed(seed).report();
        report.time = Duration::ZERO;
        format!("{report}")
    };
    assert_eq!(told(3), told(3));
}

#[test]
fn what_is_wrong_only_with_large_text_says_so() {
    let report = told(low_row, 100);
    assert_eq!(rules_of(&report), [Rule::CutText], "{report}");
    let found = &report.findings[0];
    assert!(!found.phones.contains(&Phone::Usual), "{report}");
    assert!(found.phones.contains(&Phone::LargeText), "{report}");
    let test = &found.test;
    assert!(
        test.contains("Phone::LargeText.give_to(&mut app);"),
        "{test}"
    );
    let last = "    aratu::explorer::check(&mut app);\n}\n";
    assert!(test.ends_with(last), "{test}");
}

#[test]
fn nothing_is_called_as_an_app_ends() {
    fn unwilling() -> Result<(), Error> {
        open(|| {
            on_cleanup(|| panic!("no phone calls this"));
            page().child(text("Low tide at 6:40"))
        })
    }
    let report = told(unwilling, 200);
    assert!(report.findings.is_empty(), "{report}");
}

#[test]
fn a_row_is_moved_to_another_place() {
    fn unmovable() -> Result<(), Error> {
        let boat = |at: Signal<usize>| text(move || format!("Boat {}", at.get())).padding(16.0);
        open(move || {
            let boats = list(|| 4, 52.0, boat).keys(|at| at);
            let boats = boats.reorderable(|_, to| assert!(to < 3, "no place {to}"));
            let page = column().fill().padding_edges(safe_area);
            page.child(boats.flex(1.0))
        })
    }
    let report = told(unmovable, 300);
    assert_eq!(rules_of(&report), [Rule::Panic], "{report}");
    let test = &report.findings[0].test;
    assert!(
        test.contains("app.drag_held(") || test.contains("\"Move down\""),
        "{test}"
    );
}

#[test]
fn a_text_is_held() {
    fn untouchable() -> Result<(), Error> {
        let boat = || text("Santa Maria").on_long_press(|| panic!("not this one"));
        open(move || page().child(boat()))
    }
    let report = told(untouchable, 300);
    assert_eq!(rules_of(&report), [Rule::Panic], "{report}");
    let test = &report.findings[0].test;
    assert!(test.contains("app.hold(\"Santa Maria\");"), "{test}");
}

#[test]
fn a_row_in_the_middle_of_a_long_list_is_reached() {
    fn long() -> Result<(), Error> {
        let boat = |number: usize| {
            let open = move || assert!(number != 25, "boat {number} is gone");
            let boat = row().height(52.0).on_tap(open);
            let boat = boat.accessibility_role(Role::Button);
            boat.child(text(format!("Boat {number}")))
        };
        let around = || safe_area() + Insets::all(16.0);
        open(move || {
            let boats = (0..60).map(boat);
            scroll().fill().padding_edges(around).children(boats)
        })
    }
    let report = told(long, 2_000);
    assert_eq!(rules_of(&report), [Rule::Panic], "{report}");
}

#[test]
fn a_page_that_something_in_it_keeps_from_scrolling_is_dragged_by_its_test() {
    fn stuck() -> Result<(), Error> {
        let map = || {
            let lines = (0..60).map(|line| text(format!("Line {line}")));
            column().on_touch(|_| ()).children(lines)
        };
        let around = || safe_area() + Insets::vertical(16.0);
        open(move || {
            let page = scroll().fill().padding_edges(around);
            page.child(map().padding_horizontal(16.0))
        })
    }
    let report = told(stuck, 200);
    assert_eq!(rules_of(&report), [Rule::OutOfReach], "{report}");
    let test = &report.findings[0].test;
    assert_eq!(count(test, "app.drag("), 1, "{test}");
    assert!(test.contains("assert_ne!(app.elements(), before"), "{test}");
}
