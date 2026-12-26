//! A pile of cards. One that is thrown to a side leaves it, and one that is let go springs back.

use aratu::components::{caption, page, theme, title};
use aratu::{
    Element, Pan, PanAxis, PanPhase, Signal, Spring, animate_by, column, signal, spring_from,
};

const BACK: Spring = Spring::new(2.5, 0.7);
const AWAY: Spring = Spring::new(2.0, 1.0);

pub(crate) fn sample() -> Element {
    let boats = signal(vec!["Egret", "Dipper", "Curlew", "Barnacle", "Albatross"]);
    let top_two = move || boats.with(|boats| boats[boats.len().saturating_sub(2)..].to_vec());
    let pile = column()
        .size(280.0, 360.0)
        .each_value(top_two, move |boat| card(boats, boat));
    let left = caption(move || format!("{} to go", boats.with(Vec::len)));
    let content = column().center().gap(24.0).child(pile).child(left);
    page("Cards").filled_by(content).into()
}

fn card(boats: Signal<Vec<&'static str>>, boat: &'static str) -> Element {
    let x = signal(0.0);
    let throw = move |side: f32, speed: f32| {
        animate_by(x, 500.0 * side, AWAY)
            .from_speed(speed)
            .then(move || boats.retain(|other| *other != boat));
    };
    let drag = move |pan: Pan| {
        x.update(|x| *x += pan.step[0]);
        if pan.phase == PanPhase::Moved {
            return;
        }
        let ends_at = x.get() + 0.2 * pan.speed[0];
        if ends_at.abs() > pan.size[0] / 2.0 {
            throw(ends_at.signum(), pan.speed[0]);
        } else {
            spring_from(x, 0.0, pan.speed[0], BACK);
        }
    };
    column()
        .absolute()
        .inset(0.0)
        .center()
        .radius(24.0)
        .background(theme::surface)
        .border(1.0, theme::border)
        .offset(move || [x.get(), 0.0])
        .rotation(move || x.get() / 1_000.0)
        .on_pan(PanAxis::Horizontal, drag)
        .accessibility_action("Yes", move || throw(1.0, 0.0))
        .accessibility_action("No", move || throw(-1.0, 0.0))
        .child(title(boat))
}
