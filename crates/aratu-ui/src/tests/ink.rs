//! The color of texts, icons and fields that were given none.

use aratu_scene::{Rgba, Scene};
use aratu_shell::{Appearance, Config, Error};

use crate::{Element, Headless, Icon, Signal, column, icon, run, show, signal, text, text_input};

const NIGHT: Rgba = Rgba::hex(0x101418);
const OWN: Rgba = Rgba::rgb(200, 0, 0);
const INK: Rgba = Rgba::hex(0x17211f);
const DARK_INK: Rgba = Rgba::hex(0xe8eeec);
const DOT: Icon = Icon::new(r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>"#);

fn colors(scene: &Scene) -> Vec<Rgba> {
    let mut all: Vec<Rgba> = Vec::new();
    for layer in scene.order() {
        let glyphs = &scene[*layer].glyphs;
        let shown = glyphs.rects().iter().zip(glyphs.styles());
        for (_, style) in shown.filter(|(rect, _)| rect.w > 0.0) {
            if !all.contains(&style.color) {
                all.push(style.color);
            }
        }
    }
    all.sort_by_key(|color| color.0);
    all
}

fn page(is_late: Signal<bool>) -> Element {
    let field = text_input(signal("written".to_owned())).height(40.0);
    column()
        .child(text("plain"))
        .child(icon(DOT))
        .child(field)
        .child(text("own").color(OWN))
        .child(show(is_late, || text("late")))
}

fn open(config: impl Fn() -> Config, is_late: Signal<bool>) -> Headless {
    let run = || -> Result<(), Error> { run(config(), move || page(is_late)) };
    Headless::launch(run)
}

#[test]
fn what_has_no_color_can_be_read_in_both_modes() {
    let is_late = signal(false);
    let dark = || Config {
        dark_background: Some(NIGHT),
        ..Config::default()
    };
    let mut app = open(dark, is_late);
    assert_eq!(colors(app.scene()), [Rgba::BLACK, OWN]);
    app.set_appearance(Appearance::Dark);
    assert_eq!(colors(app.scene()), [OWN, Rgba::WHITE]);
    is_late.set(true);
    app.settle();
    assert_eq!(colors(app.scene()), [OWN, Rgba::WHITE]);
    app.set_appearance(Appearance::Light);
    assert_eq!(colors(app.scene()), [Rgba::BLACK, OWN]);
}

#[test]
fn an_app_gives_its_texts_a_color() {
    let both = || Config {
        text_color: Some(INK),
        dark_background: Some(NIGHT),
        dark_text_color: Some(DARK_INK),
        ..Config::default()
    };
    let mut app = open(both, signal(false));
    assert_eq!(colors(app.scene()), [INK, OWN]);
    app.set_appearance(Appearance::Dark);
    assert_eq!(colors(app.scene()), [OWN, DARK_INK]);
}

#[test]
fn a_dark_app_has_light_letters() {
    let night = || Config {
        background: NIGHT,
        ..Config::default()
    };
    let app = open(night, signal(false));
    assert_eq!(colors(app.scene()), [OWN, Rgba::WHITE]);
}
