//! What is wrong only for a user who asked for bold letters, more contrast or less motion.

use std::f32::consts::TAU;

use aratu_components::theme;
use aratu_explorer::{Explorer, Finding, Phone, Rule, look};
use aratu_ui::{Animation, Element, Material, Rgba, canvas, column, repeat, row, signal, text};

use crate::{open, page, shown};

fn seen_on(phone: Phone, build: impl FnOnce() -> Element + 'static) -> Vec<Finding> {
    let mut app = shown(build);
    assert_eq!(look(&mut app), [], "on the usual phone");
    phone.give_to(&mut app);
    app.settle();
    look(&mut app)
}

fn rules_of(findings: &[Finding]) -> Vec<Rule> {
    findings.iter().map(|finding| finding.rule).collect()
}

// What the code says itself has to be whole, so the words are in the line of the text.
fn label() -> Element {
    text("Harbors and tides").font_size(17.0).max_lines(1)
}

// As wide as the letters are when they are not bold.
fn width_of_label() -> f32 {
    let app = shown(|| page().child(row().child(label())));
    app.find("Harbors").expect("the label").frame[2]
}

#[test]
fn a_label_that_only_bold_letters_cut_is_told() {
    let width = width_of_label();
    let with_width = |width| move || page().child(row().child(label().width(width)));
    let findings = seen_on(Phone::SmallWithBoldText, with_width(width));
    assert_eq!(rules_of(&findings), [Rule::CutText], "{findings:?}");
    let wide = with_width(1.2 * width);
    assert_eq!(seen_on(Phone::SmallWithBoldText, wide), []);
}

#[test]
fn words_that_only_a_material_was_behind_are_told() {
    let bar = |has_ground: bool| {
        move || {
            let sea = column().height(200.0).padding(20.0).background(theme::text);
            let bar = row().padding(12.0).material(Material::GLASS);
            let bar = if has_ground {
                bar.background(theme::text)
            } else {
                bar
            };
            let words = text("Now playing").color(Rgba::WHITE);
            page().child(sea.child(bar.child(words)))
        }
    };
    if cfg!(target_vendor = "apple") {
        let findings = seen_on(Phone::MoreContrast, bar(false));
        assert_eq!(rules_of(&findings), [Rule::UnreadableText], "{findings:?}");
    }
    assert_eq!(seen_on(Phone::MoreContrast, bar(true)), []);
}

#[cfg(target_vendor = "apple")]
#[test]
fn words_are_judged_on_the_tint_of_a_material() {
    let words_on = |page_color: Rgba, tint: Rgba| {
        look(&mut shown(move || {
            let sea = column().height(200.0).padding(20.0).background(page_color);
            let bar = row().padding(12.0).material(Material::GLASS.tint(tint));
            let words = text("Now playing").color(Rgba::WHITE);
            page().child(sea.child(bar.child(words)))
        }))
    };
    let [light, dark] = [Rgba::WHITE, Rgba::BLACK];
    assert_eq!(words_on(light, dark), []);
    let findings = words_on(dark, light);
    assert_eq!(rules_of(&findings), [Rule::UnreadableText], "{findings:?}");
}

fn waves(change: fn(Animation) -> Animation) -> impl FnOnce() -> Element {
    move || {
        let time = signal(0.0);
        change(repeat(time, 1.0, 2.0));
        let sea = canvas(move |canvas| {
            let height = 20.0 + 10.0 * (time.get() * TAU).sin();
            canvas.text("~", [0.0, height], 16.0, Rgba::BLACK);
        });
        page().child(text("The sea")).child(sea.size(200.0, 60.0))
    }
}

#[test]
fn a_canvas_that_goes_on_is_told_unless_it_is_essential() {
    let findings = seen_on(Phone::MoreContrast, waves(|waves| waves));
    assert_eq!(rules_of(&findings), [Rule::NeverStill], "{findings:?}");
    let place = findings[0].place.as_ref().expect("the line of `repeat`");
    assert!(place.file.ends_with("explorer/preferences.rs"), "{place}");
    assert_eq!(
        seen_on(Phone::MoreContrast, waves(Animation::essential)),
        []
    );

    let turning = || {
        let angle = signal(0.0);
        repeat(angle, TAU, 1.0);
        let mark = row().size(24.0, 24.0).background(Rgba::BLACK);
        page().child(text("Loading")).child(mark.rotation(angle))
    };
    assert_eq!(seen_on(Phone::MoreContrast, turning), []);
}

#[test]
fn an_exploration_says_on_which_phone_it_was() {
    let width = width_of_label();
    let harbor = move || {
        open(move || {
            let sea = waves(|waves| waves)();
            sea.child(row().child(label().width(width)))
        })
    };
    let report = Explorer::new(harbor).seconds(60).steps(60).report();
    let of = |rule: Rule| {
        let mut found = report.findings.iter();
        let found = found.find(|found| found.finding.rule == rule);
        found.unwrap_or_else(|| panic!("no {rule:?} in {report}"))
    };
    let still = of(Rule::NeverStill);
    assert_eq!(
        still.phones.iter().collect::<Vec<_>>(),
        [&Phone::MoreContrast]
    );
    let test = &still.test;
    assert!(
        test.contains("Phone::MoreContrast.give_to(&mut app);"),
        "{test}"
    );
    assert!(of(Rule::CutText).phones.contains(&Phone::SmallWithBoldText));
}
