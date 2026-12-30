//! The thread that has the recorder of the system, as it takes a while to open a microphone.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use aratu_ui::ReplySender;
use serde::{Deserialize, Serialize};

pub(crate) const BETWEEN_LEVELS: Duration = Duration::from_millis(50);
// What is as quiet as that below the loudest that can be recorded is taken for silence.
const SILENCE_IN_DECIBELS: f32 = -50.0;

pub(crate) trait Engine: Sized {
    fn begin(file: &Path) -> Option<Self>;
    fn go_on(&mut self) -> bool;
    fn pause(&mut self);
    fn is_going(&self) -> bool;
    fn decibels(&mut self) -> f32;
    fn end(self) -> bool;
}

pub(crate) enum Order {
    Begin(PathBuf, ReplySender<bool>),
    GoOn(ReplySender<bool>),
    Pause,
    End(ReplySender<Option<PathBuf>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum News {
    Heard { level: f32, time: Duration },
    Interrupted,
}

pub(crate) fn start<E: Engine + 'static>(tell: impl Fn(News) + Send + 'static) -> Sender<Order> {
    let (orders, received) = channel();
    let work = move || Work::<E>::default().run(&received, &tell);
    let thread = thread::Builder::new().name("aratu-microphone".into());
    let _ = thread.spawn(work);
    orders
}

pub(crate) fn level_of(decibels: f32) -> f32 {
    (1.0 - decibels / SILENCE_IN_DECIBELS).clamp(0.0, 1.0)
}

struct Work<E> {
    recording: Option<(E, PathBuf)>,
    before: Duration,
    since: Option<Instant>,
}

impl<E> Default for Work<E> {
    fn default() -> Self {
        Self {
            recording: None,
            before: Duration::ZERO,
            since: None,
        }
    }
}

impl<E: Engine> Work<E> {
    fn run(mut self, orders: &Receiver<Order>, tell: &impl Fn(News)) {
        loop {
            let order = if self.since.is_some() {
                orders.recv_timeout(BETWEEN_LEVELS)
            } else {
                orders.recv().map_err(RecvTimeoutError::from)
            };
            match order {
                Ok(order) => self.follow(order),
                Err(RecvTimeoutError::Timeout) => tell(self.listen()),
                Err(RecvTimeoutError::Disconnected) => return self.discard(),
            }
        }
    }

    fn time(&self) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    fn follow(&mut self, order: Order) {
        match order {
            Order::Begin(file, sender) => {
                self.discard();
                self.before = Duration::ZERO;
                self.recording = E::begin(&file).map(|engine| (engine, file));
                self.since = self.recording.is_some().then(Instant::now);
                sender.send(self.recording.is_some());
            }
            Order::GoOn(sender) => {
                let goes_on = self
                    .recording
                    .as_mut()
                    .is_some_and(|(engine, _)| engine.go_on());
                self.since = goes_on.then(Instant::now);
                sender.send(goes_on);
            }
            Order::Pause => self.stand_still(),
            Order::End(sender) => {
                self.stand_still();
                let recording = self.recording.take();
                sender.send(recording.and_then(|(engine, file)| {
                    let has_sound = engine.end();
                    if !has_sound {
                        let _ = fs::remove_file(&file);
                    }
                    has_sound.then_some(file)
                }));
            }
        }
    }

    fn stand_still(&mut self) {
        self.before = self.time();
        if self.since.take().is_some()
            && let Some((engine, _)) = &mut self.recording
        {
            engine.pause();
        }
    }

    fn listen(&mut self) -> News {
        let time = self.time();
        match &mut self.recording {
            Some((engine, _)) if engine.is_going() => News::Heard {
                level: level_of(engine.decibels()),
                time,
            },
            _ => {
                self.stand_still();
                News::Interrupted
            }
        }
    }

    fn discard(&mut self) {
        self.since = None;
        if let Some((engine, file)) = self.recording.take() {
            engine.end();
            let _ = fs::remove_file(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::ask_outside;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    static IS_IN_CALL: AtomicBool = AtomicBool::new(false);
    static TOLD: Mutex<Vec<&str>> = Mutex::new(Vec::new());

    struct Spoken(PathBuf);

    fn note(what: &'static str) {
        TOLD.lock().expect("the notes").push(what);
    }

    impl Engine for Spoken {
        fn begin(file: &Path) -> Option<Self> {
            note("begin");
            fs::write(file, "words").ok()?;
            Some(Self(file.to_owned()))
        }

        fn go_on(&mut self) -> bool {
            note("go on");
            !IS_IN_CALL.load(Ordering::Relaxed)
        }

        fn pause(&mut self) {
            note("pause");
        }

        fn is_going(&self) -> bool {
            !IS_IN_CALL.load(Ordering::Relaxed)
        }

        fn decibels(&mut self) -> f32 {
            -25.0
        }

        fn end(self) -> bool {
            note("end");
            self.0.exists()
        }
    }

    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("aratu-spoken-{name}-{}.m4a", std::process::id()))
    }

    #[test]
    fn a_recording_goes_on_after_a_call_and_is_deleted_if_nobody_ends_it() {
        let (tell, told) = channel();
        let mut work = Work::<Spoken>::default();
        let note = file("note");
        drop(ask_outside("a test", |sender| {
            work.follow(Order::Begin(note.clone(), sender));
        }));
        assert!(matches!(work.listen(), News::Heard { level, .. } if (level - 0.5).abs() < 0.01));
        IS_IN_CALL.store(true, Ordering::Relaxed);
        assert_eq!(work.listen(), News::Interrupted);
        let time = work.time();
        thread::sleep(Duration::from_millis(5));
        assert_eq!(work.time(), time, "nothing is recorded in a call");
        IS_IN_CALL.store(false, Ordering::Relaxed);
        drop(ask_outside("a test", |sender| {
            work.follow(Order::GoOn(sender));
        }));
        assert!(work.since.is_some());

        let (orders, received) = channel();
        drop(orders);
        let tell = move |news| tell.send(news).expect("somebody who hears it");
        work.run(&received, &tell);
        assert!(told.try_recv().is_err() && !note.exists());
        let notes = TOLD.lock().expect("the notes");
        assert_eq!(*notes, ["begin", "pause", "go on", "end"]);
    }

    #[test]
    fn a_level_goes_from_silence_to_the_loudest() {
        let levels = [-160.0, -50.0, -25.0, 0.0, 3.0].map(level_of);
        assert_eq!(levels, [0.0, 0.0, 0.5, 1.0, 1.0]);
    }
}
