//! An episode with a bar to move in it. It goes on out of sight, with its buttons on the lock screen.

use std::time::Duration;

use aratu::media::{NowPlaying, Player};
use aratu::prelude::*;

const EPISODE: &str = "https://tides.example/low-tide.mp3";
const SPEEDS: [f32; 3] = [1.0, 1.5, 2.0];

pub(crate) fn sample() -> Element {
    let player = Player::new(EPISODE);
    player.set_now_playing(NowPlaying::new("Low tide").artist("Harbor Radio"));
    let speed = signal(0);
    effect(move || player.set_speed(SPEEDS[speed.get()]));

    let times = row()
        .justify(Justify::SpaceBetween)
        .child(caption(move || minutes(player.position())))
        .child(caption(move || {
            minutes(player.duration().unwrap_or_default())
        }));
    let failed = || caption("It could not be loaded. The button tries again.");
    page("Low tide")
        .child(slider(player.progress()).label("Place in the episode"))
        .child(times)
        .child(buttons(player))
        .child(segmented(speed, SPEEDS.map(|speed| format!("{speed}×"))))
        .child(show(move || player.error().is_some(), failed))
        .into()
}

fn buttons(player: Player) -> Element {
    let icon = move || {
        if player.is_playing() {
            icons::PAUSE
        } else {
            icons::PLAY
        }
    };
    let label = move || if player.is_playing() { "Pause" } else { "Play" };
    let back = move || player.seek_by(-15.0);
    let forward = move || player.seek_by(15.0);
    row()
        .justify(Justify::Center)
        .gap(24.0)
        .child(icon_button(icons::UNDO, "Back 15 seconds", back))
        .child(icon_button(icon, label, move || player.toggle()))
        .child(icon_button(icons::REDO, "Forward 15 seconds", forward))
}

fn minutes(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
