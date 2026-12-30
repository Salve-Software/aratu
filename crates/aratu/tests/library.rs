//! A library of somebody else, made of what is public alone: names that a thread of its own keeps.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use aratu::{
    Config, Element, Error, FirstAnswer, Headless, Input, Lived, Pointer, Replay, Sender, Signal,
    WorkGuard, column, is_taped, list_of, listen, signal, tape_live, text, work_guard,
};

type Names = Vec<String>;

struct Job {
    run: Box<dyn FnOnce(&mut Kept) + Send>,
    is_alone: bool,
    guard: WorkGuard,
}

#[derive(Default)]
struct Kept {
    names: Names,
    readers: Vec<Sender<Names>>,
}

impl Kept {
    fn run(mut self, jobs: &mpsc::Receiver<Job>) {
        while let Ok(first) = jobs.recv() {
            let mut guards = Vec::new();
            let mut next = Some(first);
            while let Some(job) = next {
                (job.run)(&mut self);
                guards.push(job.guard);
                next = (!job.is_alone).then(|| jobs.try_recv().ok()).flatten();
            }
            self.readers.retain(Sender::is_heard);
            for reader in &self.readers {
                reader.send(self.names.clone());
            }
        }
    }
}

#[derive(Clone)]
struct Store(mpsc::Sender<Job>);

impl Store {
    fn open() -> Self {
        let (sender, jobs) = mpsc::channel();
        thread::spawn(move || Kept::default().run(&jobs));
        Self(sender)
    }

    fn ask(&self, run: impl FnOnce(&mut Kept) + Send + 'static) {
        let _ended = self.0.send(Job {
            run: Box::new(run),
            is_alone: is_taped(),
            guard: work_guard(),
        });
    }

    fn add(&self, name: &str) {
        let name = name.to_owned();
        self.ask(move |kept| kept.names.push(name));
    }

    fn names(&self) -> Signal<Names> {
        let names = signal(Names::new());
        let reader = listen(move |new| names.set(new));
        let first = FirstAnswer::new();
        let (awaited, later) = (Arc::clone(&first), reader.clone());
        self.ask(move |kept| {
            if let Err(names) = awaited.offer(kept.names.clone()) {
                later.send(names);
            }
            kept.readers.push(later);
        });
        if let Some(known) = first.wait(|names| reader.send(names)) {
            names.set(known);
        }
        names
    }
}

fn app() -> Element {
    let store = Store::open();
    store.add("Ada");
    let names = store.names();
    let add = move || {
        for name in ["Grace", "Mary"] {
            store.add(name);
        }
    };
    column()
        .child(text("Add").padding(10.0).on_tap(add))
        .child(text(move || format!("{} names", names.with(Vec::len))))
        .child(list_of(names, String::clone, |name| text(name)).flex(1.0))
}

fn run() -> Result<(), Error> {
    aratu::run(Config::default(), app)
}

#[test]
fn what_a_library_reads_is_there_in_the_first_frame() {
    let mut app = Headless::launch(run);
    assert_eq!(app.read(), ["Add", "1 names", "Ada"]);
    app.tap("Add");
    app.settle();
    assert_eq!(app.read(), ["Add", "3 names", "Ada", "Grace", "Mary"]);
}

#[test]
fn with_a_slow_disk_it_comes_a_moment_later() {
    Headless::set_slow_disk(true);
    let mut app = Headless::launch(run);
    assert_eq!(app.read(), ["Add", "0 names"]);
    app.settle();
    assert_eq!(app.read(), ["Add", "1 names", "Ada"]);
}

#[test]
fn a_session_of_an_app_with_a_library_is_played_as_it_was() {
    let tap = |count: u64| {
        let (x, y, pointer) = (20.0, 20.0, Pointer::Touch(1));
        let time = Duration::from_millis(80 + 45 * count);
        [
            (time, Input::Down { x, y, pointer }),
            (time, Input::Up { x, y, pointer }),
        ]
    };
    let taps = (0..8).flat_map(tap).collect();
    let length = Duration::from_millis(600);
    let Lived { tape, read, .. } = tape_live([300.0, 500.0], taps, length, run);
    assert_eq!(read[1].trim(), "17 names");

    let mut replay = Replay::of(&tape, run).expect("a tape");
    replay.play();
    let again = replay.elements().into_iter();
    let again = again.map(|element| format!("{} {}", element.label, element.value));
    assert_eq!(again.collect::<Vec<_>>(), read);
    assert_eq!(replay.difference(), None);
}
