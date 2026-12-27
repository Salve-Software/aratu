//! What an exploration found, as a compiler tells it: what, where, what to do, and a test that fails.

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use aratu_ui::{Image, Phrase, Rect, Rgba, images};

use crate::finding::{Finding, Place, Rule};
use crate::old::Spot;
use crate::phone::Phone;
use crate::session::Way;
use crate::visits::OTHER_PHONES;

const LINE: f32 = 6.0;
const MARK: Rgba = Rgba::rgb(255, 0, 80);

pub(crate) const MOST_IN_FULL: usize = 8;

pub(crate) type Key = (Rule, String);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Proof {
    Panic,
    Told,
    Old(Spot),
    Loads,
    Look,
    Stuck,
    Silent,
    Early(String),
    Lost(String),
    Blank(String),
    Nothing,
}

/// A finding, with the way to it.
#[derive(Clone, Debug)]
pub struct Found {
    pub finding: Finding,
    /// Those that it was seen on.
    pub phones: BTreeSet<Phone>,
    /// A test that fails until it is repaired.
    pub test: String,
    /// The file with its picture.
    pub picture: Option<String>,
    pub after_steps: usize,
    pub after: Duration,
    pub(crate) way: Way,
    pub(crate) proof: Proof,
}

/// What an exploration saw and found.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub findings: Vec<Found>,
    pub screens: usize,
    pub steps: usize,
    pub launches: usize,
    pub time: Duration,
    /// The file with the first screens as a small phone with text at 200% shows them.
    pub sheet: Option<String>,
}

impl Found {
    pub(crate) fn new(finding: Finding, phone: Phone, way: Way, proof: Proof) -> Self {
        Self {
            finding,
            phones: BTreeSet::from([phone]),
            test: String::new(),
            picture: None,
            after_steps: 0,
            after: Duration::ZERO,
            way,
            proof,
        }
    }

    pub(crate) fn key(&self) -> Key {
        key_of(&self.finding)
    }

    fn where_seen(&self) -> String {
        if self.phones.len() == 1 + OTHER_PHONES.len() {
            return "every phone".into();
        }
        let names: Vec<&str> = self.phones.iter().map(|phone| name_of(*phone)).collect();
        names.join("; ")
    }
}

fn name_of(phone: Phone) -> &'static str {
    match phone {
        Phone::Usual => "the usual phone",
        Phone::Dark => "dark mode",
        Phone::Small => "a small phone, of 320 by 568 points",
        Phone::OnItsSide => "a phone on its side",
        Phone::LargeText => "a phone with text at 200%",
        Phone::SmallWithLargeText => "a small phone with text at 200%",
        Phone::SmallWithBoldText => "a small phone with bold letters",
        Phone::MoreContrast => "a phone with more contrast and less motion",
    }
}

pub(crate) fn key_of(finding: &Finding) -> Key {
    let place = finding.place.as_ref();
    let place = place.map(|place| format!("{}:{}", place.file, place.line));
    (
        finding.rule,
        place.unwrap_or_else(|| finding.problem.clone()),
    )
}

pub(crate) fn write_test(name: &str, way: &[String], proof: &Proof) -> String {
    let check = match proof {
        Proof::Panic | Proof::Nothing => "",
        Proof::Told => "assert_eq!(aratu::take_warnings(), []);",
        Proof::Old(_) => "assert_eq!(app.read(), before, \"what was shown is old\");",
        Proof::Loads => &format!(
            "assert!(app.find({:?}).is_none(), \"it still loads\");",
            Phrase::Loading.text()
        ),
        Proof::Look => "aratu::explorer::check(&mut app);",
        Proof::Stuck => "assert_ne!(app.elements(), before, \"a finger does not scroll it\");",
        Proof::Silent => {
            "let waiting = app.read();\napp.settle();\nassert_ne!(app.read(), waiting, \"nothing \
             tells that the server failed\");"
        }
        Proof::Early(text) => {
            &format!("assert!(app.find({text:?}).is_none(), \"nobody knows that yet\");")
        }
        Proof::Lost(label) => &format!("assert!(app.find({label:?}).is_some(), \"it is gone\");"),
        Proof::Blank(label) => &format!("assert!(aratu::explorer::is_drawn(&app, {label:?}));"),
    };
    let begin = (*proof == Proof::Told).then_some("aratu::take_warnings();");
    let way = way.iter().flat_map(|code| code.lines());
    let lines = begin.into_iter().chain(way).chain(check.lines());
    let lines: Vec<String> = lines.map(|line| format!("    {line}")).collect();
    format!("#[test]\nfn {name}() {{\n{}\n}}\n", lines.join("\n"))
}

pub(crate) fn name_of_test(rule: Rule) -> &'static str {
    match rule {
        Rule::Panic => "nothing_panics",
        Rule::NeverRests => "the_app_comes_to_rest",
        Rule::NeverStill => "nothing_moves_on_for_who_asked_for_less_motion",
        Rule::LoadsForever => "loading_comes_to_an_end",
        Rule::Warning => "nothing_is_told_in_development",
        Rule::NoServer => "the_server_answers",
        Rule::SilentServer => "a_failure_of_the_server_is_told",
        Rule::ToldTooEarly => "nothing_is_told_before_it_is_known",
        Rule::NothingToSee => "an_empty_screen_says_why",
        Rule::OutOfReach => "everything_can_be_reached",
        Rule::UnreadableText => "each_text_can_be_read",
        Rule::CutText => "no_text_is_cut",
        Rule::Overflow => "everything_fits_in_its_box",
        Rule::Overlap => "nothing_is_over_something_else",
        Rule::UnderBars => "nothing_is_under_the_bars_of_the_phone",
        Rule::NotRestored => "the_app_comes_back_as_it_was",
        Rule::DeadButton => "each_button_does_something",
        Rule::UnnamedControl => "each_control_has_a_name",
        Rule::SmallControl => "each_control_is_large_enough",
        Rule::UndescribedImage => "each_image_is_described",
        Rule::NoMargin => "the_content_has_a_margin",
    }
}

impl fmt::Display for Found {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}", self.finding)?;
        writeln!(out, "  = seen on: {}", self.where_seen())?;
        if let Some(file) = &self.picture {
            writeln!(out, "  = picture: {file}")?;
        }
        if self.test.is_empty() {
            return Ok(());
        }
        write!(
            out,
            "  = this test fails until it is repaired:\n\n{}",
            self.test
        )
    }
}

impl fmt::Display for Report {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            findings,
            screens,
            steps,
            time,
            sheet,
            ..
        } = self;
        let seconds = time.as_secs_f32();
        write!(
            out,
            "the explorer used the app for {seconds:.1} s, {steps} steps on {screens} screens, "
        )?;
        let count = match findings.len() {
            0 => {
                writeln!(out, "and found nothing wrong")?;
                let Some(sheet) = sheet else { return Ok(()) };
                return writeln!(
                    out,
                    "look at {sheet}: what is only ugly on a small phone with large text shows there"
                );
            }
            1 => "one thing that is wrong. Repair it".into(),
            count => format!("{count} things that are wrong. Repair each"),
        };
        writeln!(
            out,
            "and found {count} at its line, and run this test again"
        )?;
        for (at, found) in findings.iter().enumerate().take(MOST_IN_FULL) {
            write!(out, "\n{}. {found}", at + 1)?;
        }
        for (at, found) in findings.iter().enumerate().skip(MOST_IN_FULL) {
            let Finding { problem, place, .. } = &found.finding;
            let place = place.as_ref().map(Place::to_string).unwrap_or_default();
            write!(out, "\n{}. {problem} {place}", at + 1)?;
        }
        Ok(())
    }
}

pub(crate) fn framed(picture: &Image, frame: Rect, scale: f32) -> Image {
    let [x, y, w, h] = [frame.x, frame.y, frame.w, frame.h].map(|side| side * scale);
    let around = Rect::new(x - LINE, y - LINE, w + 2.0 * LINE, h + 2.0 * LINE);
    let whole = Rect::new(0.0, 0.0, picture.width() as f32, picture.height() as f32);
    let Some(Rect { x, y, w, h }) = around.intersection(whole) else {
        return picture.clone();
    };
    let bars = [
        [x, y, w, LINE],
        [x, y + h - LINE, w, LINE],
        [x, y, LINE, h],
        [x + w - LINE, y, LINE, h],
    ];
    let mut framed = picture.clone();
    for [x, y, w, h] in bars {
        let size = [w, h].map(|side| side.max(1.0) as u32);
        let bar = images::blank(size, MARK);
        framed = images::draw_over(&framed, &bar, [x as i32, y as i32], size);
    }
    framed
}
