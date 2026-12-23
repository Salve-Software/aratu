//! A page of settings, in rows.

use aratu::components::{Theme, list_row, segmented, set_theme};
use aratu::{Element, Rgba, Signal, column, effect, saved};

use crate::group;

const ACCENTS: [(&str, u32, u32); 3] = [
    ("Mangrove", 0x0f766e, 0x35bfad),
    ("Crab", 0xc2410c, 0xfb923c),
    ("Tide", 0x1d4ed8, 0x7aa2ff),
];

pub(crate) fn follow_accent() -> Signal<usize> {
    let accent = saved("accent", 0_usize);
    effect(move || {
        let (_, light, dark) = ACCENTS[accent.get() % ACCENTS.len()];
        let mut theme = Theme::default();
        theme.light.accent = Rgba::hex(light);
        theme.dark.accent = Rgba::hex(dark);
        set_theme(theme);
    });
    accent
}

pub(crate) fn content(accent: Signal<usize>) -> Element {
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
    let accents = segmented(accent, ACCENTS.map(|(name, ..)| name));
    column()
        .gap(20.0)
        .child(group("Accent color", [accents].into_iter()))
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
