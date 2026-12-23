use aratu::components::{Theme, segmented, set_theme};
use aratu::{Element, Rgba, effect, signal};

const ACCENTS: [(&str, u32, u32); 3] = [
    ("Mangrove", 0x0f766e, 0x35bfad),
    ("Crab", 0xc2410c, 0xfb923c),
    ("Tide", 0x1d4ed8, 0x7aa2ff),
];

pub(crate) fn sample() -> Element {
    let chosen = signal(0);
    effect(move || {
        let (_, light, dark) = ACCENTS[chosen.get()];
        let mut theme = Theme::default();
        theme.light.accent = Rgba::hex(light);
        theme.dark.accent = Rgba::hex(dark);
        set_theme(theme);
    });
    segmented(chosen, ACCENTS.map(|(name, ..)| name))
}
