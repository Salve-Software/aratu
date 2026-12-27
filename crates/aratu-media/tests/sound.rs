//! Short sounds, in an app that a test drives.

use std::time::Duration;

use aratu_media::{MediaSource, Sound, played, playing};
use aratu_ui::{Headless, after, column, show, signal, text};

const KEY: &[u8] = b"RIFF the sound of a key";
const BELL: &[u8] = b"RIFF the sound of a bell";

#[test]
fn a_sound_is_heard_at_each_tap() {
    let mut app = Headless::new(400.0, 800.0, 1.0, || {
        let (key, bell) = (Sound::new(KEY), Sound::new(BELL).volume(0.4));
        column()
            .child(text("One").on_tap(move || key.play()))
            .child(text("Done").on_tap(move || bell.play()))
    });
    assert_eq!(played(), []);
    for label in ["One", "One", "Done"] {
        app.tap(label);
    }
    assert_eq!(played(), [KEY, KEY, BELL].map(MediaSource::from));
    assert_eq!(playing(), [], "it is over at once");
}

#[test]
fn a_timer_rings_when_its_time_is_over() {
    let mut app = Headless::new(400.0, 800.0, 1.0, || {
        let bell = Sound::new(BELL);
        after(Duration::from_mins(5), move || bell.play());
        text("Breathe")
    });
    app.advance(299.0);
    assert_eq!(played(), []);
    app.advance(1.1);
    assert_eq!(played(), [BELL.into()]);
}

#[test]
fn the_same_bytes_are_one_sound() {
    let _app = Headless::new(400.0, 800.0, 1.0, column);
    assert_eq!(Sound::new(KEY), Sound::new(KEY));
    assert_ne!(Sound::new(KEY), Sound::new(BELL));
    assert_ne!(Sound::new(KEY), Sound::new(KEY).volume(0.5));
}

#[test]
fn a_sound_stays_loaded_for_a_while_after_its_screen_and_no_longer() {
    let is_open = signal(true);
    let last = signal(None);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let page = move || {
            let key = Sound::new(KEY);
            last.set(Some(key));
            text("Keys")
        };
        show(is_open, page)
    });
    let key = last.get().expect("a sound");
    is_open.set(false);
    app.advance(1.0);
    key.play();
    assert_eq!(played().len(), 1, "the tap that closed the screen is heard");
    is_open.set(true);
    app.advance(30.0);
    assert_eq!(last.get(), Some(key), "it was still there");
    key.play();
    assert_eq!(played().len(), 2);
    is_open.set(false);
    app.advance(30.0);
    key.play();
    assert_eq!(played().len(), 2, "nothing is left of it");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a `Sound` is in the app or in a file, to be heard at once")]
fn a_sound_is_not_at_an_address() {
    Sound::new("https://tides.example/bell.mp3");
}
