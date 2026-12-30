//! A report of an error of Aratu itself, which an app met in development. A page of GitHub opens with all of it
//! filled in, and whoever runs the app sends it.

use std::env::consts::{ARCH, OS};
use std::process::Command;
use std::{panic, thread};

use anyhow::{Context, Result};
use aratu_dev::Crash;
use serde_json::Value;

use crate::command::run;
use crate::device::Device;
use crate::output::{status, warn};
use crate::project::Project;

const REPOSITORY: &str = "Salve-Software/aratu";
const FORM: &str = "found-in-development.yml";
const SEARCH: &str = "https://api.github.com/search/issues";
const SECONDS_TO_SEARCH: &str = "5";
const MOST_OF_A_TITLE: usize = 90;
// GitHub refuses a longer address.
const LONGEST_ADDRESS: usize = 7_000;

#[derive(Clone)]
pub(crate) struct Report {
    crash: Crash,
    versions: String,
}

impl Report {
    pub(crate) fn new(crash: Crash, device: &Device, project: &Project) -> Self {
        let versions = [
            format!("Aratu {}", project.framework_version),
            device.system(),
            format!("{OS} on {ARCH}"),
            run(Command::new("rustc").arg("--version")).unwrap_or_default(),
        ];
        Self {
            crash,
            versions: versions.map(|text| text.trim().to_owned()).join(", "),
        }
    }

    pub(crate) fn offer(&self) {
        warn(
            "Broke",
            format!(
                "in Aratu itself, at crates/{}. If what it says is nothing that your app can change, `b` and \
                 Enter report it: a page opens, filled in, and you send it",
                self.crash.place
            ),
        );
    }

    pub(crate) fn open(self) {
        thread::spawn(move || {
            let address = match self.known() {
                Some(known) => {
                    status("Known", &known);
                    known
                }
                None => self.address(),
            };
            if open_in_browser(&address).is_ok() {
                status("Opened", "the page in your browser");
            } else {
                warn("Open", address);
            }
        });
    }

    fn known(&self) -> Option<String> {
        let (file, _) = self.crash.place.rsplit_once(':')?;
        let asked = format!("q=repo:{REPOSITORY} is:issue in:body \"{file}\"");
        let mut ask = Command::new("curl");
        ask.args(["--silent", "--fail", "--max-time", SECONDS_TO_SEARCH]);
        ask.args(["--get", "--data-urlencode", &asked, SEARCH]);
        issue_about(&self.crash.place, &run(&mut ask).ok()?)
    }

    fn address(&self) -> String {
        let Crash { said, place, calls } = &self.crash;
        let first_line = said.lines().next().unwrap_or_default();
        let title = format!("{} ({place})", cut(first_line, MOST_OF_A_TITLE));
        let place = format!("crates/{place}");
        let (mut said, mut calls) = (said.as_str(), calls.as_str());
        loop {
            let fields = [
                ("template", FORM),
                ("title", &title),
                ("said", said),
                ("place", &place),
                ("calls", calls),
                ("versions", &self.versions),
            ];
            let fields = fields.map(|(name, text)| format!("{name}={}", encoded(text)));
            let address = format!(
                "https://github.com/{REPOSITORY}/issues/new?{}",
                fields.join("&")
            );
            if address.len() <= LONGEST_ADDRESS {
                return address;
            }
            match calls.rsplit_once('\n') {
                Some((shorter, _)) => calls = shorter,
                None => said = cut(said, said.len() / 2),
            }
        }
    }
}

// Nobody can type a key by then, so the page is printed.
pub(crate) fn tell_of_own_panics() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |told| {
        before(told);
        let said = told.payload_as_str().unwrap_or("no text");
        let place = told.location().and_then(|location| {
            let place = place_in_the_tool(location.file())?;
            Some(format!("{place}:{}", location.line()))
        });
        if let Some(place) = place.filter(|_| !said.contains("Broken pipe")) {
            let crash = Crash {
                said: said.to_owned(),
                place,
                calls: String::new(),
            };
            let versions = format!("the tool {}, {OS} on {ARCH}", env!("CARGO_PKG_VERSION"));
            let address = Report { crash, versions }.address();
            warn(
                "Broke",
                format!(
                    "the tool itself, which is an error of Aratu. This page reports it, and you send it:\n{address}"
                ),
            );
        }
    }));
}

fn place_in_the_tool(file: &str) -> Option<String> {
    let file = file.replace('\\', "/");
    let start = file.rfind(concat!(env!("CARGO_PKG_NAME"), "/src/"))?;
    Some(file[start..].to_owned())
}

fn cut(text: &str, most: usize) -> &str {
    &text[..text.floor_char_boundary(most)]
}

fn encoded(text: &str) -> String {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
    let letter = |byte| {
        if is_plain(byte) {
            char::from(byte).to_string()
        } else {
            format!("%{byte:02X}")
        }
    };
    text.bytes().map(letter).collect()
}

fn issue_about(place: &str, found: &str) -> Option<String> {
    let found: Value = serde_json::from_str(found).ok()?;
    let issues = found["items"].as_array()?;
    let is_about_it = |issue: &&Value| {
        let body = issue["body"].as_str().unwrap_or_default();
        let mut after = body.split(place).skip(1);
        after.any(|rest| !rest.starts_with(|next: char| next.is_ascii_digit()))
    };
    let issue = issues.iter().find(is_about_it)?;
    issue["html_url"].as_str().map(str::to_owned)
}

fn open_in_browser(address: &str) -> Result<()> {
    let (program, arguments): (_, &[&str]) = match OS {
        "macos" => ("open", &[]),
        "windows" => ("rundll32", &["url.dll,FileProtocolHandler"]),
        _ => ("xdg-open", &[]),
    };
    let opened = run(Command::new(program).args(arguments).arg(address));
    opened.map(drop).context("there is no browser")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(said: &str, calls: &str) -> Report {
        Report {
            crash: Crash {
                said: said.into(),
                place: "aratu-ui/src/list.rs:12".into(),
                calls: calls.into(),
            },
            versions: "Aratu 0.2.0, Android 17".into(),
        }
    }

    #[test]
    fn the_form_has_a_field_for_each_part_of_the_address() {
        let address = report("índice & más\nof two lines", "aratu_ui::list::measure\n…").address();
        let (page, fields) = address.split_once('?').expect("the fields");
        assert_eq!(page, "https://github.com/Salve-Software/aratu/issues/new");
        assert!(
            fields.contains("title=%C3%ADndice%20%26%20m%C3%A1s%20%28aratu-ui%2F"),
            "{fields}"
        );
        let form = include_str!("../../../.github/ISSUE_TEMPLATE/found-in-development.yml");
        for field in fields.split('&') {
            let (name, _) = field.split_once('=').expect("a name");
            let is_there = form.contains(&format!("id: {name}\n"));
            assert!(is_there || ["template", "title"].contains(&name), "{name}");
        }
    }

    #[test]
    fn a_long_report_loses_its_first_calls_and_stays_an_address() {
        let calls = "aratu_ui::a_function_with_a_long_name\n".repeat(400);
        let address = report("short", &calls).address();
        assert!(
            (6_000..=LONGEST_ADDRESS).contains(&address.len()),
            "{}",
            address.len()
        );
        assert!(address.ends_with("versions=Aratu%200.2.0%2C%20Android%2017"));
        let address = report(&"çã".repeat(4_000), "").address();
        assert!(address.len() <= LONGEST_ADDRESS);
    }

    #[test]
    fn a_place_in_the_tool_has_no_folder_of_its_user() {
        let own = place_in_the_tool(r"C:\Users\ana\aratu\crates\aratu-cli\src\run.rs");
        assert_eq!(own.as_deref(), Some("aratu-cli/src/run.rs"));
        assert_eq!(
            place_in_the_tool("/Users/ana/.cargo/x/anyhow-1/src/lib.rs"),
            None
        );
        assert_eq!(
            place_in_the_tool(file!()).as_deref(),
            Some("aratu-cli/src/report.rs")
        );
    }

    #[test]
    fn an_issue_about_the_same_line_is_known() {
        let found = r#"{"items": [
            {"html_url": "https://github.com/a/1", "body": "crates/aratu-ui/src/list.rs:120"},
            {"html_url": "https://github.com/a/2", "body": null},
            {"html_url": "https://github.com/a/3", "body": "at crates/aratu-ui/src/list.rs:12\n"}
        ]}"#;
        let about = |line: &str| issue_about(&format!("aratu-ui/src/list.rs:{line}"), found);
        assert_eq!(about("12").as_deref(), Some("https://github.com/a/3"));
        assert_eq!(about("13"), None);
        assert_eq!(issue_about("aratu-ui/src/list.rs:12", "no JSON"), None);
    }
}
