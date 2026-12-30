//! A note that is spoken: bars go by with the voice, and then it is heard again.

use std::time::Duration;

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::components::{list_row, theme};
use aratu::media::Player;
use aratu::microphone::{Recorder, RecorderState};
use aratu::{Element, canvas, column, effect, show, signal, spawn, untrack};

use crate::{Message, section};

const BAR: f32 = 3.0;
const STEP: f32 = 6.0;
const MOST_BARS: usize = 60;

pub(crate) fn note(message: Message) -> Element {
    let (recorder, player, is_kept) = (Recorder::new(), Player::empty(), signal(false));
    let toggle = move || {
        if recorder.is_recording() {
            return recorder.pause();
        }
        player.pause();
        spawn(async move {
            if let Err(error) = recorder.start().await {
                message.set(Some(error.to_string()));
            }
        });
    };
    let keep = move || {
        spawn(async move {
            if let Some(file) = recorder.stop().await {
                player.load(file);
                is_kept.set(true);
            }
        });
    };
    let record = list_row(move || match recorder.state() {
        RecorderState::Idle => "Record a note",
        RecorderState::Recording => "Pause the note",
        RecorderState::Paused => "Go on with the note",
    });
    let record = record
        .subtitle(move || minutes(recorder.time()))
        .on_tap(toggle);
    let is_begun = move || recorder.state() != RecorderState::Idle;
    let spoken = show(is_begun, move || {
        let keep = list_row("Keep the note").on_tap(keep);
        column().child(bars(recorder)).child(keep)
    });
    let heard = show(is_kept, move || {
        let time = move || minutes(player.position());
        let hear = list_row("Hear the note").subtitle(time);
        hear.on_tap(move || player.toggle()).into()
    });
    section("A note", [record.into(), spoken, heard])
}

fn bars(recorder: Recorder) -> Element {
    let levels = signal(Vec::<f32>::new());
    effect(move || {
        recorder.time();
        let level = untrack(|| recorder.level());
        levels.update(|levels| {
            levels.push(level);
            let too_many = levels.len().saturating_sub(MOST_BARS);
            levels.drain(..too_many);
        });
    });
    let bars = canvas(move |canvas| levels.with(|levels| draw(canvas, levels)));
    column()
        .padding(16.0)
        .child(bars.height(48.0).accessibility_hidden())
}

fn draw(canvas: &mut Canvas, levels: &[f32]) {
    let [width, height] = canvas.size();
    let color = theme::accent();
    for (at, level) in levels.iter().rev().enumerate() {
        let x = width - BAR - at as f32 * STEP;
        let reach = (height * level - BAR).max(1.0) / 2.0;
        let bar = Path::line([-reach, reach].map(|end| [x, height / 2.0 + end]));
        canvas.stroke(&bar, Stroke::new(BAR).rounded(), color);
    }
}

fn minutes(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
