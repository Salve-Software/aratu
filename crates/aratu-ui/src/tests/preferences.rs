use aratu_shell::Preferences;

use crate::{
    Appearance, Element, Headless, Rgba, Signal, appearance, column, effect, prefers_bold_text,
    prefers_more_contrast, prefers_reduced_motion, prefers_reduced_transparency, signal, text,
    text_input,
};

const ALL: Preferences = Preferences {
    reduced_motion: true,
    added_weight: Preferences::BOLD_TEXT,
    more_contrast: true,
    reduced_transparency: true,
};

fn asked() -> [bool; 4] {
    [
        prefers_reduced_motion(),
        prefers_bold_text(),
        prefers_more_contrast(),
        prefers_reduced_transparency(),
    ]
}

fn page() -> Element {
    let shown =
        |name: &'static str, asks: fn() -> bool| text(move || format!("{name}: {}", asks()));
    column()
        .child(shown("Less motion", prefers_reduced_motion))
        .child(shown("Bold letters", prefers_bold_text))
        .child(shown("More contrast", prefers_more_contrast))
        .child(shown(
            "Nothing shines through",
            prefers_reduced_transparency,
        ))
}

#[test]
fn an_app_hears_what_its_user_asked_of_all_apps() {
    let mut app = Headless::new(400.0, 800.0, 1.0, page);
    let mut change = |change: fn(&mut Headless, bool), name: &str| {
        assert_eq!(asked(), [false; 4]);
        change(&mut app, true);
        assert!(app.find(&format!("{name}: true")).is_some(), "at once");
        assert_eq!(asked().iter().filter(|asks| **asks).count(), 1, "{name}");
        change(&mut app, false);
        assert!(app.find(&format!("{name}: false")).is_some(), "and back");
    };
    change(Headless::set_reduced_motion, "Less motion");
    change(Headless::set_bold_text, "Bold letters");
    change(Headless::set_more_contrast, "More contrast");
    change(Headless::set_reduced_transparency, "Nothing shines through");
}

#[test]
fn an_app_opens_on_a_phone_that_is_set_already() {
    Headless::set_preferences(ALL);
    let seen = signal(Vec::new());
    let watch = move || {
        effect(move || seen.update(|seen| seen.push(asked())));
        page()
    };
    let app = Headless::new(400.0, 800.0, 1.0, watch);
    assert_eq!(seen.get(), [[true; 4]], "from the first frame");
    assert!(app.find("Less motion: true").is_some());

    Headless::set_preferences(Preferences::NONE);
    let _another_phone = Headless::new(400.0, 800.0, 1.0, page);
    assert_eq!(asked(), [false; 4]);
}

#[test]
fn what_reads_one_setting_does_not_run_for_the_text_size() {
    let runs = signal(0);
    let count = move |runs: Signal<i32>| {
        effect(move || {
            prefers_reduced_motion();
            runs.set(runs.get_untracked() + 1);
        });
        column()
    };
    let mut app = Headless::new(400.0, 800.0, 1.0, move || count(runs));
    app.set_text_scale(1.5);
    app.set_appearance(Appearance::Dark);
    app.set_reduced_motion(false);
    assert_eq!(runs.get(), 1);
    app.set_reduced_motion(true);
    assert_eq!(runs.get(), 2);
}

#[test]
fn more_contrast_is_apart_from_light_and_dark() {
    let mut app = Headless::new(400.0, 800.0, 1.0, column);
    app.set_more_contrast(true);
    app.set_appearance(Appearance::Dark);
    assert_eq!(
        (appearance(), prefers_more_contrast()),
        (Appearance::Dark, true)
    );
    app.set_more_contrast(false);
    assert_eq!(
        (appearance(), prefers_more_contrast()),
        (Appearance::Dark, false)
    );
}

#[test]
fn a_placeholder_is_seen_with_more_contrast() {
    let open = || {
        let field = text_input(signal(String::new())).placeholder("Name");
        let own = text_input(signal(String::new())).placeholder("Email");
        let own = own.placeholder_color(Rgba::rgb(9, 9, 9));
        Headless::new(200.0, 100.0, 1.0, move || column().child(field).child(own))
    };
    let inks = |app: &Headless| {
        let layers = app.scene().layers().iter();
        let glyphs = layers.flat_map(|layer| layer.glyphs.styles().to_vec());
        let mut inks: Vec<Rgba> = glyphs.map(|glyph| glyph.color).collect();
        inks.sort_by_key(|ink| ink.0);
        inks.dedup();
        inks
    };
    let own = Rgba::rgb(9, 9, 9);
    let mut app = open();
    assert_eq!(inks(&app), [Rgba::new(0, 0, 0, 102), own]);
    app.set_more_contrast(true);
    let seen = [Rgba::new(0, 0, 0, 191), own];
    assert_eq!(inks(&app), seen);
    drop(app);
    Headless::set_preferences(ALL);
    let app = open();
    Headless::set_preferences(Preferences::NONE);
    assert_eq!(inks(&app), seen, "from the first frame");
}
