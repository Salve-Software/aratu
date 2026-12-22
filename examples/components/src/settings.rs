//! A page of settings, in rows.

use aratu::components::{
    Theme, caption, card, list_row, nav_bar, segmented, separator, set_theme, switch,
};
use aratu::{Element, Insets, Rgba, Signal, column, effect, saved};

use crate::page;

const ACCENTS: [(&str, u32, u32); 3] = [
    ("Mangrove", 0x0f766e, 0x35bfad),
    ("Crab", 0xc2410c, 0xfb923c),
    ("Tide", 0x1d4ed8, 0x7aa2ff),
];

pub(crate) fn screen() -> Element {
    let accent = saved("accent", 0_usize);
    effect(move || {
        let (_, light, dark) = ACCENTS[accent.get() % ACCENTS.len()];
        let mut theme = Theme::default();
        theme.light.accent = Rgba::hex(light);
        theme.dark.accent = Rgba::hex(dark);
        set_theme(theme);
    });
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
    let content = column()
        .gap(20.0)
        .child(group(
            "Accent color",
            segmented(accent, ACCENTS.map(|(name, ..)| name)),
        ))
        .child(group("General", rows(toggles)))
        .child(group("About", about()));
    page(nav_bar("Settings"), content)
}

fn group(title: &'static str, content: Element) -> Element {
    column()
        .gap(8.0)
        .child(caption(title).padding_edges(Insets::horizontal(4.0)))
        .child(content)
}

fn rows<const N: usize>(toggles: [(&'static str, &'static str, Signal<bool>); N]) -> Element {
    let rows = toggles.into_iter().map(|(title, subtitle, is_on)| {
        list_row(title)
            .subtitle(subtitle)
            .trailing(switch(is_on).label(title))
    });
    divided(rows.map(Element::from))
}

fn about() -> Element {
    let rows =
        ["Privacy", "Terms", "Licenses"].map(|title| list_row(title).chevron().on_tap(|| {}));
    divided(rows.into_iter().map(Element::from))
}

fn divided(rows: impl Iterator<Item = Element>) -> Element {
    let lines = rows
        .enumerate()
        .flat_map(|(at, row)| [(at > 0).then(separator), Some(row)]);
    card().padding(0.0).gap(0.0).children(lines.flatten())
}
