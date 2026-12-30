use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aratu_system::{Microphone, ask_for_file, cache_directory};
use aratu_ui::{
    AppState, Headless, Sender, Signal, app_state, ask_outside, batch, effect, listen_outside,
    on_cleanup, signal, untrack,
};

use crate::worker::{News, Order, start};
use crate::{Error, platform, request_permission, test_phone};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecorderState {
    #[default]
    Idle,
    Recording,
    /// By `pause`, by a call, or as the app went out of sight. `start` goes on in the same file.
    Paused,
}

/// Records what is said near the phone into a file, for as long as the app is in sight. It ends with the screen that
/// made it, and what was not kept by `stop` is deleted then. What it returns is reactive.
#[derive(Clone, Copy)]
pub struct Recorder {
    state: Signal<RecorderState>,
    level: Signal<f32>,
    time: Signal<Duration>,
    inner: Signal<Rc<Inner>>,
}

struct Inner {
    news: Option<Sender<News>>,
    orders: RefCell<Option<mpsc::Sender<Order>>>,
    is_starting: Cell<bool>,
}

impl Inner {
    fn order(&self, order: Order) {
        let mut orders = self.orders.borrow_mut();
        let news = self.news.clone();
        let orders = orders.get_or_insert_with(|| {
            start::<platform::Engine>(move |heard| {
                if let Some(news) = &news {
                    news.send(heard);
                }
            })
        });
        let _ = orders.send(order);
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Recorder {
    /// Creates one while a screen is described. The microphone opens with `start`.
    pub fn new() -> Self {
        let state = signal(RecorderState::Idle);
        let level = signal(0.0);
        let time = signal(Duration::ZERO);
        let news = listen_outside("recorder", move |news| {
            if state.get_untracked() != RecorderState::Recording {
                return;
            }
            batch(|| match news {
                News::Heard {
                    level: now,
                    time: so_far,
                } => {
                    level.set(now);
                    time.set(so_far);
                }
                News::Interrupted => {
                    state.set(RecorderState::Paused);
                    level.set(0.0);
                }
            });
        });
        let inner = Rc::new(Inner {
            news,
            orders: RefCell::default(),
            is_starting: Cell::default(),
        });
        let recorder = Self {
            state,
            level,
            time,
            inner: signal(Rc::clone(&inner)),
        };
        effect(move || {
            if app_state() == AppState::Hidden {
                untrack(|| recorder.pause());
            }
        });
        on_cleanup(move || {
            inner.orders.take();
            test_phone::hang_up(state, Microphone::Closed);
        });
        recorder
    }

    /// Begins to record, or goes on after a pause. It asks for the permission if that is undecided. The music of other
    /// apps stands still for as long.
    pub async fn start(self) -> Result<(), Error> {
        let inner = self.inner.get_untracked();
        let state = self.state.get_untracked();
        if state == RecorderState::Recording || inner.is_starting.replace(true) {
            return Ok(());
        }
        let started = self.start_from(state, &inner).await;
        inner.is_starting.set(false);
        started
    }

    async fn start_from(self, state: RecorderState, inner: &Inner) -> Result<(), Error> {
        if !request_permission().await.is_granted() {
            return Err(Error::NotAllowed);
        }
        let is_new = state == RecorderState::Idle;
        let begins = if Headless::is_asked() {
            test_phone::pick_up(self.state, inner.news.clone(), is_new)
        } else {
            let asked = ask_outside("the microphone", |sender| {
                inner.order(if is_new {
                    Order::Begin(place_for_file(), sender)
                } else {
                    Order::GoOn(sender)
                });
            });
            asked.await.unwrap_or(false)
        };
        if !inner.is_starting.get() {
            return Ok(());
        }
        if !begins {
            return Err(Error::Unavailable);
        }
        batch(|| {
            if is_new {
                self.time.set(Duration::ZERO);
            }
            self.state.set(RecorderState::Recording);
        });
        if untrack(app_state) == AppState::Hidden {
            self.pause();
        }
        Ok(())
    }

    /// Stands still until `start`.
    pub fn pause(self) {
        if self.state.get_untracked() != RecorderState::Recording {
            return;
        }
        if Headless::is_asked() {
            test_phone::hang_up(self.state, Microphone::Paused);
        } else {
            self.inner.get_untracked().order(Order::Pause);
        }
        batch(|| {
            self.state.set(RecorderState::Paused);
            self.level.set(0.0);
        });
    }

    /// Ends the recording and returns its file, which is in the cache directory: AAC in an `m4a`, which both systems and
    /// browsers play. `None` if nothing was recorded.
    pub async fn stop(self) -> Option<PathBuf> {
        if self.state.get_untracked() == RecorderState::Idle {
            return None;
        }
        batch(|| {
            self.state.set(RecorderState::Idle);
            self.level.set(0.0);
        });
        if Headless::is_asked() {
            test_phone::hang_up(self.state, Microphone::Closed);
            return test_phone::recorded(&place_for_file());
        }
        let inner = self.inner.get_untracked();
        ask_for_file("recording", |sender| inner.order(Order::End(sender))).await
    }

    /// Ends the recording and deletes it.
    pub fn discard(self) {
        let inner = self.inner.get_untracked();
        inner.orders.take();
        inner.is_starting.set(false);
        test_phone::hang_up(self.state, Microphone::Closed);
        batch(|| {
            self.state.set(RecorderState::Idle);
            self.level.set(0.0);
            self.time.set(Duration::ZERO);
        });
    }

    pub fn state(self) -> RecorderState {
        self.state.get()
    }

    pub fn is_recording(self) -> bool {
        self.state.with(|state| *state == RecorderState::Recording)
    }

    /// Returns how long the recording is, without its pauses.
    pub fn time(self) -> Duration {
        self.time.get()
    }

    /// Returns how loud it is now, from 0 to 1, twenty times in a second: for bars that move with a voice.
    pub fn level(self) -> f32 {
        self.level.get()
    }
}

fn place_for_file() -> PathBuf {
    let folder = cache_directory().join("recordings");
    let _ = fs::create_dir_all(&folder);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    folder.join(format!("{}.m4a", time.as_nanos()))
}

#[cfg(test)]
mod tests {
    use aratu_system::{Permission, answer_requests_with};
    use aratu_ui::{column, spawn, text};

    use super::*;
    use crate::{begin_call, end_call, record_with, speak};

    struct Note {
        app: Headless,
        recorder: Recorder,
        started: Signal<Option<Result<(), Error>>>,
        kept: Signal<Option<PathBuf>>,
    }

    fn open() -> Note {
        let (started, kept, made) = (signal(None), signal(None), signal(None));
        let app = Headless::new(200.0, 200.0, 1.0, move || {
            let recorder = Recorder::new();
            made.update(|made| *made = Some(recorder));
            let start = move || spawn(async move { started.set(Some(recorder.start().await)) });
            let stop = move || spawn(async move { kept.set(recorder.stop().await) });
            column()
                .child(text("Start").on_tap(start))
                .child(text("Stop").on_tap(stop))
        });
        let recorder = made.with_untracked(|made| *made).expect("one recorder");
        Note {
            app,
            recorder,
            started,
            kept,
        }
    }

    #[test]
    fn a_note_is_kept_without_its_pauses() {
        answer_requests_with(Permission::Granted);
        let mut note = open();
        let recorder = note.recorder;
        note.app.tap("Stop");
        assert_eq!(note.kept.get(), None, "nothing was said");

        speak(0.6);
        note.app.tap("Start");
        note.app.advance(2.0);
        assert_eq!(note.started.get(), Some(Ok(())));
        assert!(recorder.is_recording() && (recorder.level() - 0.6).abs() < 0.01);
        recorder.pause();
        note.app.advance(5.0);
        assert_eq!(
            (recorder.state(), recorder.level()),
            (RecorderState::Paused, 0.0)
        );
        note.app.tap("Start");
        note.app.advance(1.0);
        let time = recorder.time().as_secs_f32();
        assert!((2.7..=3.1).contains(&time), "{time} s, not eight");

        let spoken = cache_directory().join("spoken.m4a");
        fs::write(&spoken, "words").expect("a file");
        record_with(move || Some(spoken.clone()));
        note.app.tap("Stop");
        note.app.settle();
        let kept = note.kept.get().expect("a file");
        assert_eq!(fs::read(kept).expect("a file"), b"words");
        assert_eq!(recorder.state(), RecorderState::Idle);

        note.app.tap("Start");
        assert_eq!(recorder.time(), Duration::ZERO, "another note begins");
        recorder.discard();
        assert_eq!(recorder.state(), RecorderState::Idle);
    }

    #[test]
    fn a_call_pauses_a_recording_and_another_has_to_wait() {
        answer_requests_with(Permission::Granted);
        let mut note = open();
        note.app.tap("Start");
        note.app.advance(1.0);
        begin_call();
        note.app.advance(1.0);
        assert_eq!(note.recorder.state(), RecorderState::Paused);
        note.app.tap("Start");
        note.app.settle();
        assert_eq!(note.started.get(), Some(Err(Error::Unavailable)));
        end_call();
        assert_eq!(note.recorder.state(), RecorderState::Paused);
        note.app.tap("Start");
        note.app.advance(1.0);
        assert_eq!(note.started.get(), Some(Ok(())));
        assert!(note.recorder.time().as_secs_f32() < 2.1);
    }

    #[test]
    fn nobody_is_heard_without_leave_or_out_of_sight() {
        answer_requests_with(Permission::Denied);
        let mut note = open();
        note.app.tap("Start");
        note.app.settle();
        assert_eq!(note.started.get(), Some(Err(Error::NotAllowed)));
        assert_eq!(note.recorder.state(), RecorderState::Idle);
        drop(note);

        answer_requests_with(Permission::Granted);
        let mut note = open();
        note.app.tap("Start");
        note.app.advance(1.0);
        assert!(note.recorder.is_recording());
        note.app.set_app_state(AppState::Hidden);
        note.app.advance(1.0);
        assert_eq!(note.recorder.state(), RecorderState::Paused);
    }
}
