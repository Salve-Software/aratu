//! What players, the microphone and a call on one phone have to know of each other. The first two are of two crates.

use std::sync::OnceLock;

use aratu_ui::on_test_phone;

#[cfg(target_os = "ios")]
use crate::sound_session;

type Listener = OnceLock<fn(SoundNews)>;

static PLAYERS: Listener = OnceLock::new();
static RECORDER: Listener = OnceLock::new();

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundNews {
    MicrophoneOpened,
    MicrophoneClosed,
    CallBegan,
    CallEnded,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Microphone {
    Closed,
    Paused,
    Open,
}

#[derive(Default)]
struct Call {
    is_going: bool,
}

/// Tells the players of the app of its microphone, and of the calls of a test.
#[doc(hidden)]
pub fn tell_players_with(listener: fn(SoundNews)) {
    let _is_known = PLAYERS.set(listener);
}

/// Tells the recorder of the app of the calls of a test.
#[doc(hidden)]
pub fn tell_recorder_with(listener: fn(SoundNews)) {
    let _is_known = RECORDER.set(listener);
}

/// Has the players stand still while the microphone is open, and returns whether the system lets it be. On Android the
/// system tells them by itself.
#[doc(hidden)]
pub fn set_microphone(microphone: Microphone) -> bool {
    let is_open = microphone == Microphone::Open;
    let tell_players = |news| PLAYERS.get().map(|tell| tell(news));
    if is_open {
        tell_players(SoundNews::MicrophoneOpened);
    }
    #[cfg(target_os = "ios")]
    let is_let = sound_session::set_microphone(microphone);
    #[cfg(not(target_os = "ios"))]
    let is_let = true;
    if !is_open {
        tell_players(SoundNews::MicrophoneClosed);
    }
    is_let
}

/// Begins a call on the phone of a headless app, for tests: what is heard of the app stops for it, and what it records.
pub fn begin_call() {
    set_call(true, SoundNews::CallBegan);
}

/// Ends the call of a headless app, for tests: what was heard goes on.
pub fn end_call() {
    set_call(false, SoundNews::CallEnded);
}

#[doc(hidden)]
pub fn is_in_call() -> bool {
    on_test_phone(|call: &mut Call| call.is_going)
}

fn set_call(is_going: bool, news: SoundNews) {
    on_test_phone(|call: &mut Call| call.is_going = is_going);
    for tell in [&PLAYERS, &RECORDER].into_iter().filter_map(OnceLock::get) {
        tell(news);
    }
}
