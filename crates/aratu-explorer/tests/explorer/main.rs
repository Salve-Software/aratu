//! What the explorer says of small apps, each with one thing that is wrong, or none.

mod controls;
mod drawings;
mod early;
mod exploring;
mod preferences;
mod servers;
mod texts;

use aratu_explorer::{Rule, look};
use aratu_ui::{
    Config, Element, Error, Headless, Icon, Insets, Role, column, row, run, safe_area, text,
};

const STAR: Icon =
    Icon::new(r#"<svg viewBox="0 0 24 24"><path fill="black" d="M4 4h16v16H4z"/></svg>"#);

fn shown(build: impl FnOnce() -> Element + 'static) -> Headless {
    let mut app = Headless::launch(move || run(Config::default(), build));
    app.settle();
    app
}

fn rules_of(build: impl FnOnce() -> Element + 'static) -> Vec<Rule> {
    let findings = look(&mut shown(build));
    findings.iter().map(|finding| finding.rule).collect()
}

fn page() -> Element {
    column()
        .fill()
        .padding_edges(|| safe_area() + Insets::all(16.0))
}

fn plain_button(name: &'static str) -> Element {
    let button = row()
        .height(48.0)
        .center()
        .on_tap(|| {})
        .accessibility_role(Role::Button);
    button.child(text(name))
}

fn title(name: &'static str) -> Element {
    text(name).font_size(28.0).accessibility_role(Role::Header)
}

fn open(app: impl FnOnce() -> Element + 'static) -> Result<(), Error> {
    run(Config::default(), app)
}
