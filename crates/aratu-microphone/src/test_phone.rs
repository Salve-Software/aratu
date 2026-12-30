//! The microphone of a test. Its time goes on with `advance`, and nobody is heard.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use aratu_system::{Microphone, SoundNews, is_in_call, set_microphone, tell_recorder_with};
use aratu_ui::{Sender, Signal, Timer, after, now, on_test_phone, unowned};

use crate::RecorderState;
use crate::worker::{BETWEEN_LEVELS, News};

type Speaker = Rc<dyn Fn() -> Option<PathBuf>>;

thread_local! {
    static SPEAKER: RefCell<Option<Speaker>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Phone {
    level: f32,
    recording: Option<Recording>,
}

struct Recording {
    state: Signal<RecorderState>,
    news: Option<Sender<News>>,
    time: Duration,
    next: Option<Timer>,
}

/// Records for a headless app, for tests: returns a file with sound, of which the app gets a copy, or `None` for a phone
/// that heard nothing. Without it each recording is an empty file.
pub fn record_with(speak: impl Fn() -> Option<PathBuf> + 'static) {
    SPEAKER.set(Some(Rc::new(speak)));
}

/// Speaks into the microphone of a headless app from now on, for tests, as loud as `level` says, from 0 to 1.
pub fn speak(level: f32) {
    on_test_phone(|phone: &mut Phone| phone.level = level.clamp(0.0, 1.0));
}

pub(crate) fn pick_up(
    state: Signal<RecorderState>,
    news: Option<Sender<News>>,
    is_new: bool,
) -> bool {
    tell_recorder_with(hear_of_phone);
    if is_in_call() {
        return false;
    }
    set_microphone(Microphone::Open);
    on_test_phone(|phone: &mut Phone| {
        let before = phone.recording.take();
        let before = before.filter(|before| before.state == state && !is_new);
        phone.recording = Some(Recording {
            state,
            news,
            time: before.map_or(Duration::ZERO, |before| before.time),
            next: None,
        });
    });
    hear_later();
    true
}

fn hear_of_phone(news: SoundNews) {
    if news != SoundNews::CallBegan {
        return;
    }
    let state = on_test_phone(|phone: &mut Phone| {
        let recording = phone.recording.as_ref()?;
        if let Some(news) = &recording.news {
            news.send(News::Interrupted);
        }
        Some(recording.state)
    });
    if let Some(state) = state {
        hang_up(state, Microphone::Paused);
    }
}

fn hear_later() {
    let began = now();
    let next = unowned(|| {
        after(BETWEEN_LEVELS, move || {
            let is_there = on_test_phone(|phone: &mut Phone| {
                let level = phone.level;
                let Some(recording) = &mut phone.recording else {
                    return false;
                };
                recording.time += now() - began;
                if let Some(news) = &recording.news {
                    news.send(News::Heard {
                        level,
                        time: recording.time,
                    });
                }
                true
            });
            if is_there {
                hear_later();
            }
        })
    });
    on_test_phone(|phone: &mut Phone| {
        if let Some(recording) = &mut phone.recording {
            recording.next = Some(next);
        }
    });
}

pub(crate) fn hang_up(state: Signal<RecorderState>, microphone: Microphone) {
    let next = on_test_phone(|phone: &mut Phone| {
        let recording = phone.recording.as_mut();
        recording.filter(|it| it.state == state)?.next.take()
    });
    if let Some(next) = next {
        next.cancel();
        set_microphone(microphone);
    }
}

pub(crate) fn recorded(file: &Path) -> Option<PathBuf> {
    let sound = match SPEAKER.with_borrow(Clone::clone) {
        Some(speak) => fs::read(speak()?).ok()?,
        None => Vec::new(),
    };
    fs::write(file, sound).ok()?;
    Some(file.to_owned())
}
