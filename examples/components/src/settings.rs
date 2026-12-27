//! A page of settings, in rows.

use std::iter;

use aratu::components::{Theme, list_row, segmented, set_theme};
use aratu::{Appearance, Element, Rgba, Signal, column, effect, saved, set_appearance};

use crate::group;

const ACCENTS: [(&str, u32, u32); 3] = [
    ("Mangrove", 0x0f766e, 0x35bfad),
    ("Crab", 0xc2410c, 0xfb923c),
    ("Tide", 0x1d4ed8, 0x7aa2ff),
];

const APPEARANCES: [(&str, Option<Appearance>); 3] = [
    ("System", None),
    ("Light", Some(Appearance::Light)),
    ("Dark", Some(Appearance::Dark)),
];

#[derive(Clone, Copy)]
pub(crate) struct Looks {
    accent: Signal<usize>,
    appearance: Signal<usize>,
}

pub(crate) fn follow_looks() -> Looks {
    let appearance = saved("appearance", 0_usize);
    effect(move || set_appearance(APPEARANCES[appearance.get() % APPEARANCES.len()].1));
    let accent = saved("accent", 0_usize);
    effect(move || {
        let (_, light, dark) = ACCENTS[accent.get() % ACCENTS.len()];
        let mut theme = Theme::default();
        theme.light.accent = Rgba::hex(light);
        theme.dark.accent = Rgba::hex(dark);
        set_theme(theme);
    });
    Looks { accent, appearance }
}

pub(crate) fn content(looks: Looks) -> Element {
    let toggles = [
        (
            "Notifications",
            "Sounds and badges",
            saved("notifications", true),
        ),
        ("Backup", "Every night, on Wi-Fi", saved("backup", false)),
        (
            "Large previews",
            "In the list of notes",
            saved("previews", true),
        ),
    ];
    let accents = segmented(looks.accent, ACCENTS.map(|(name, ..)| name));
    let appearances = segmented(looks.appearance, APPEARANCES.map(|(name, _)| name));
    column()
        .gap(20.0)
        .child(group("Appearance", iter::once(appearances.into())))
        .child(group("Accent color", iter::once(accents.into())))
        .child(group("General", rows(toggles)))
        .child(group("About", about()))
}

fn rows<const N: usize>(
    toggles: [(&'static str, &'static str, Signal<bool>); N],
) -> impl Iterator<Item = Element> {
    let row = |(title, subtitle, is_on)| list_row(title).subtitle(subtitle).switch(is_on).into();
    toggles.into_iter().map(row)
}

fn about() -> impl Iterator<Item = Element> {
    let row = |title| list_row(title).chevron().on_tap(|| {}).into();
    ["Privacy", "Terms", "Licenses"].into_iter().map(row)
}
