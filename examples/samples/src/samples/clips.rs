//! Clips in a feed. Each plays by itself with no sound while it is on the screen, until it is to be heard.

use aratu::media::{Player, video};
use aratu::prelude::*;

const CLIPS: [(&str, &str); 3] = [
    ("Low tide", "https://tides.example/low.mp4"),
    ("The boat comes in", "https://tides.example/boat.mp4"),
    ("Crabs", "https://tides.example/crabs.mp4"),
];

pub(crate) fn sample() -> Element {
    page("Clips").children(CLIPS.map(clip)).into()
}

fn clip((name, address): (&'static str, &'static str)) -> Element {
    let player = Player::new(address);
    let is_heard = move || player.volume() > 0.0;
    let icon = move || {
        if is_heard() {
            icons::SOUND
        } else {
            icons::SOUND_OFF
        }
    };
    let label = move || {
        let next = if is_heard() { "Mute" } else { "Listen to" };
        format!("{next} {name}")
    };
    let switch = move || player.set_volume(if is_heard() { 0.0 } else { 1.0 });
    let words = row()
        .center()
        .child(body(name).flex(1.0))
        .child(icon_button(icon, label, switch));
    column()
        .gap(8.0)
        .child(video(player).autoplay().radius(16.0))
        .child(words)
}
