use aratu::prelude::*;

const ANA: &[u8] = include_bytes!("../../images/ana.png");
const GREEN: Rgba = Rgba::hex(0x22c55e);

pub(crate) fn sample() -> Element {
    let ana = avatar("Ana Ribeiro").image(Some(ANA.into()));
    let olga = avatar("Olga Ivanova").color(Rgba::hex(0x7c3aed));
    let online = badge_dot(true).color(GREEN).label("Online");
    column()
        .child(
            list_row("Ana Ribeiro")
                .subtitle("At the pier")
                .leading(online.on(ana)),
        )
        .child(separator())
        .child(
            list_row("Olga Ivanova")
                .subtitle("Out at sea")
                .leading(olga),
        )
        .child(separator())
        .child(list_row("A new sailor").leading(avatar("")))
}
