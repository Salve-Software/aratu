//! What the explorer says of an app whose server fails, is slow or has nothing, and that comes back.

use aratu_components::spinner;
use aratu_explorer::{Explorer, Report, Rule};
use aratu_ui::net::{Receive, Request, Response, Result as Answer, respond_with, transfer};
use aratu_ui::{
    Element, Error, Signal, Stack, column, fetch, has_slow_disk, saved, show, signal, spawn, stack,
    text, text_area,
};

use crate::{open, page, plain_button};

const HARBORS: &str = "https://harbors.example/v1/harbors";

fn answer_with(body: &'static str) {
    respond_with(move |_| {
        Ok(Response {
            status: 200,
            body: body.into(),
            ..Response::default()
        })
    });
}

fn told(run: fn() -> Result<(), Error>) -> Report {
    Explorer::new(run).seconds(60).steps(300).report()
}

fn rules_of(run: fn() -> Result<(), Error>) -> Vec<Rule> {
    let findings = told(run).findings;
    findings.iter().map(|found| found.finding.rule).collect()
}

fn harbors(failed: fn() -> Option<&'static str>) -> Element {
    let shown = signal("Loading the harbors".to_owned());
    spawn(async move {
        let answer = fetch(HARBORS).await;
        let names = answer.and_then(|answer| answer.ok()?.json::<Vec<String>>());
        match names {
            Ok(names) if names.is_empty() => shown.set("No harbors yet".into()),
            Ok(names) => shown.set(names.join(" and ")),
            Err(_) => {
                if let Some(words) = failed() {
                    shown.set(words.into());
                }
            }
        }
    });
    page().child(text(shown))
}

#[test]
fn a_server_that_the_test_does_not_answer_for_is_told() {
    let report = told(|| open(|| harbors(|| Some("No answer"))));
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::NoServer);
    assert!(found.finding.problem.contains(HARBORS), "{report}");
    let place = found.finding.place.as_ref().expect("the line of the test");
    assert!(place.file.ends_with("explorer/servers.rs"), "{report}");
}

#[test]
fn a_failure_that_nobody_is_told_of_is_found() {
    fn silent() -> Result<(), Error> {
        answer_with(r#"["Santos", "Paraty"]"#);
        open(|| harbors(|| None))
    }
    let report = told(silent);
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::SilentServer);
    assert!(found.test.contains("let waiting = app.read();"), "{report}");
    assert!(
        found.test.contains("Err(aratu::net::Error::Unreachable)"),
        "{report}"
    );
}

#[test]
fn a_transfer_that_tries_again_by_itself_is_not_silent() {
    struct Nobody;
    impl Receive for Nobody {
        fn head(&mut self, _response: Response) {}

        fn data(&mut self, _bytes: &[u8]) {}

        fn room(&self) -> usize {
            usize::MAX
        }

        fn end(self: Box<Self>, _result: Answer<()>) {}
    }
    fn film() -> Result<(), Error> {
        answer_with("a film");
        open(|| {
            std::mem::forget(transfer(Request::get(HARBORS), Box::new(Nobody)));
            page().child(text("The film comes as soon as it can"))
        })
    }
    assert_eq!(rules_of(film), []);
}

#[test]
fn what_loads_forever_is_told() {
    fn screen(ends: bool) -> Element {
        let (is_loading, names) = (signal(true), signal(None));
        spawn(async move {
            let answer = fetch(HARBORS).await;
            let read = answer.and_then(|answer| answer.json::<Vec<String>>());
            names.set(Some(match read {
                Ok(names) => names.join(" and "),
                Err(_) => "No answer".into(),
            }));
            is_loading.set(!ends);
        });
        let names = move || names.get().unwrap_or_default();
        page()
            .child(text(names))
            .child(show(is_loading, spinner))
            .child(text("Harbors near you"))
    }
    fn forever() -> Result<(), Error> {
        answer_with(r#"["Santos", "Paraty"]"#);
        open(|| screen(false))
    }
    fn for_a_while() -> Result<(), Error> {
        answer_with(r#"["Santos", "Paraty"]"#);
        open(|| screen(true))
    }
    let report = told(forever);
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::LoadsForever, "{report}");
    let end = "    app.advance(10.0);\n    app.settle();\n    assert!(app.find(\"Loading\")";
    assert!(found.test.contains(end), "{report}");
    assert_eq!(rules_of(for_a_while), []);
}

#[test]
fn an_app_that_tells_what_failed_is_fine() {
    fn honest() -> Result<(), Error> {
        answer_with(r#"["Santos", "Paraty"]"#);
        open(|| harbors(|| Some("The server cannot be reached")))
    }
    assert_eq!(rules_of(honest), []);
}

#[test]
fn an_answer_with_nothing_in_it_is_tried() {
    fn trusting() -> Result<(), Error> {
        answer_with(r#"["Santos", "Paraty"]"#);
        open(|| {
            let shown = signal("Loading the harbors".to_owned());
            spawn(async move {
                let answer = fetch(HARBORS).await;
                let names = answer.and_then(|answer| answer.json::<Vec<String>>());
                shown.set(names.map_or("No answer".into(), |names| names[0].clone()));
            });
            page().child(text(shown))
        })
    }
    let report = told(trusting);
    let panics = report
        .findings
        .iter()
        .filter(|found| found.finding.rule == Rule::Panic);
    let tests: Vec<&str> = panics.map(|found| found.test.as_str()).collect();
    assert_eq!(tests.len(), 1, "{report}");
    assert!(tests[0].contains("body: \"[]\".into()"), "{report}");
}

#[test]
fn a_disk_that_is_slow_is_tried() {
    fn hasty() -> Result<(), Error> {
        open(|| {
            assert!(!has_slow_disk(), "no rows yet");
            page().child(text("Santos"))
        })
    }
    let report = told(hasty);
    assert_eq!(report.findings.len(), 1, "{report}");
    let found = &report.findings[0];
    assert!(
        found.test.contains("aratu::database::delay_first_rows();"),
        "{report}"
    );
}

fn two_screens(screens: Stack<bool>, draft: fn() -> Signal<String>) -> Element {
    stack(screens, move |is_second| {
        if is_second {
            let draft = draft();
            let note = text_area(draft).height(200.0).accessibility_label("Note");
            page().child(crate::title("New note")).child(note)
        } else {
            let list = page().child(crate::title("Notes"));
            list.child(plain_button("Write").on_tap(move || screens.push(true)))
        }
    })
}

#[test]
fn a_screen_that_is_not_there_when_the_app_comes_back_is_told() {
    fn forgets() -> Result<(), Error> {
        open(|| two_screens(Stack::new(false), || saved("draft", String::new())))
    }
    fn remembers() -> Result<(), Error> {
        let stack = || Stack::saved("screens", false);
        open(move || two_screens(stack(), || saved("draft", String::new())))
    }
    let report = told(forgets);
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::NotRestored);
    assert!(
        found.finding.problem.ends_with("than “New note”"),
        "{report}"
    );
    assert!(found.test.contains("app.restart(run);"), "{report}");
    assert_eq!(rules_of(remembers), []);
}

#[test]
fn a_long_text_that_is_gone_when_the_app_comes_back_is_told() {
    fn forgets() -> Result<(), Error> {
        let stack = || Stack::saved("screens", false);
        open(move || two_screens(stack(), || signal(String::new())))
    }
    let report = told(forgets);
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::NotRestored);
    assert!(
        found.finding.problem.contains("written in “Note” is gone"),
        "{report}"
    );
}

#[test]
fn a_page_with_nothing_wrong_has_no_findings() {
    assert_eq!(
        rules_of(|| open(|| page().child(column().child(text("Santos"))))),
        []
    );
}
