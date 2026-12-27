//! What the explorer says of an app that tells that there is nothing before it knows.

use aratu_database::Database;
use aratu_explorer::{Explorer, Report, Rule};
use aratu_ui::net::{Response, respond_with};
use aratu_ui::{Element, Error, Signal, fetch, measured_list, show, signal, spawn, text};

use crate::{open, page, plain_button, title};

const SOME: &str = r#"["Santos", "Paraty"]"#;
const FOOTER: &str = "From the harbor office";

fn told(run: fn() -> Result<(), Error>) -> Report {
    Explorer::new(run).seconds(60).steps(400).report()
}

fn answer_with(harbors: impl Fn() -> String + 'static) {
    respond_with(move |_| {
        Ok(Response {
            status: 200,
            body: harbors().into(),
            ..Response::default()
        })
    });
}

fn ask_for_harbors(answered: impl FnOnce(Result<Vec<String>, String>) + 'static) {
    spawn(async move {
        let answer = fetch("https://harbors.example/v1/harbors").await;
        let names = answer.and_then(|answer| answer.ok()?.json());
        answered(names.map_err(|_| "The server cannot be reached".to_owned()));
    });
}

fn harbors(is_patient: bool) -> Element {
    let (names, is_answered) = (signal(Vec::<String>::new()), signal(false));
    let failure = signal(String::new());
    ask_for_harbors(move |answer| {
        is_answered.set(true);
        match answer {
            Ok(found) => names.set(found),
            Err(reason) => failure.set(reason),
        }
    });
    let is_empty = move || {
        let is_known = is_answered.get() || !is_patient;
        is_known && names.with(Vec::is_empty) && failure.with(String::is_empty)
    };
    page()
        .child(title("Harbors"))
        .child(show(is_empty, || text("No harbors yet")))
        .child(text(move || names.get().join(" and ")))
        .child(text(failure))
}

#[test]
fn a_list_that_is_called_empty_before_the_server_answered_is_told() {
    fn hasty() -> Result<(), Error> {
        answer_with(|| SOME.into());
        open(|| harbors(false))
    }
    fn patient() -> Result<(), Error> {
        answer_with(|| SOME.into());
        open(|| harbors(true))
    }
    let report = told(hasty);
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::ToldTooEarly, "{report}");
    let place = found.finding.place.as_ref().expect("the line of the text");
    assert!(place.file.ends_with("explorer/early.rs"), "{report}");
    for line in [
        "aratu::net::delay_answers(std::time::Duration::from_secs(4));",
        "assert!(app.find(\"No harbors yet\").is_none(), \"nobody knows that yet\");",
    ] {
        assert!(found.test.contains(line), "{report}");
    }
    let report = told(patient);
    assert!(report.findings.is_empty(), "{report}");
}

#[test]
fn what_a_long_list_pushes_out_of_sight_is_not_taken_for_gone() {
    fn long() -> Result<(), Error> {
        answer_with(|| {
            let names: Vec<String> = (1..=60)
                .map(|number| format!("\"Pier {number}\""))
                .collect();
            format!("[{}]", names.join(","))
        });
        open(|| {
            let names = signal(Vec::<String>::new());
            ask_for_harbors(move |answer| {
                names.set(answer.unwrap_or_else(|reason| vec![reason]));
            });
            let shown = move |index: Signal<usize>| {
                let name = move || names.with(|names| names.get(index.get()).cloned());
                text(move || name().unwrap_or_else(|| FOOTER.into()))
            };
            let count = move || names.with(Vec::len) + 1;
            let rows = measured_list(count, 48.0, shown).flex(1.0);
            page().child(title("Harbors")).child(rows)
        })
    }
    let report = told(long);
    assert!(report.findings.is_empty(), "{report}");
}

fn notes(is_patient: bool) -> Element {
    let tables = &["CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL)"];
    let database = Database::open("notes.db", tables);
    let titles = database.live::<String, _>("SELECT title FROM notes", ());
    let add = move || {
        drop(database.execute("INSERT INTO notes (title) VALUES ('Milk')", ()));
    };
    let is_empty = move || {
        if is_patient {
            titles.is_empty()
        } else {
            titles.with(Vec::is_empty)
        }
    };
    let count = move || match titles.with(Vec::len) {
        0 => String::new(),
        count => format!("{count} times milk"),
    };
    page()
        .child(title("Notes"))
        .child(plain_button("Add").on_tap(add))
        .child(show(is_empty, || text("No notes yet")))
        .child(text(count))
}

#[test]
fn a_list_that_is_called_empty_before_the_disk_was_read_is_told() {
    let report = told(|| open(|| notes(false)));
    let [found] = &report.findings[..] else {
        panic!("{report}");
    };
    assert_eq!(found.finding.rule, Rule::ToldTooEarly, "{report}");
    let end = "    app.settle();\n    app.relaunch(run);\n    \
               assert!(app.find(\"No notes yet\").is_none(), \"nobody knows that yet\");\n}";
    assert!(found.test.contains(end), "{report}");
    assert!(
        found.test.contains("aratu::database::delay_first_rows();"),
        "{report}"
    );
    let report = told(|| open(|| notes(true)));
    assert!(report.findings.is_empty(), "{report}");
}
