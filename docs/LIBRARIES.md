# A library for apps of Aratu

For a crate that apps depend on beside Aratu: a database, a set of controls, an SDK of somebody else. It is made
with what `aratu docs` lists, and that is enough. `crates/aratu/tests/library.rs` in the sources is a small one.

## 1. What it depends on

```toml
[dependencies]
aratu = { git = "https://github.com/Salve-Software/aratu", tag = "v0.2.0", features = ["system"] }
```

- It depends on `aratu`. The crates behind it, such as `aratu-ui`, change in any version.
- An app and its libraries name the same version of Aratu in the same words. Of two tags, or a tag and a branch,
  Cargo makes two Aratus, and a `Signal` of the library is not one of the app. So a library says in its README
  which of its versions goes with which of Aratu.
- A feature that it names is in each app that depends on it: only those that it calls itself.
- The SDK that it wraps is in its own `Cargo.toml`: `aratu docs sdks` and `aratu docs sdks-android`.

## 2. A thread of its own

`background` is for work that ends. What stays open, as a file or a connection, has a thread, which is asked by a
channel:

```rust
type Job = (Box<dyn FnOnce(&mut Shelf) + Send>, WorkGuard);

pub struct Store(mpsc::Sender<Job>);

impl Store {
    pub fn open() -> Self {
        let folder = data_directory();
        let (sender, jobs) = mpsc::channel::<Job>();
        thread::spawn(move || {
            let mut shelf = Shelf::read(&folder);
            for (job, guard) in jobs {
                job(&mut shelf);
                drop(guard);
            }
        });
        Self(sender)
    }

    fn ask(&self, job: impl FnOnce(&mut Shelf) + Send + 'static) {
        let _has_ended = self.0.send((Box::new(job), work_guard()));
    }
}
```

- `work_guard()` is made on the UI thread and dropped once the answer is sent. `Headless::settle` waits for it.
- What a signal is set to comes through the `Sender` of `listen`, and what somebody awaits through `reply`. The
  signals themselves stay on the UI thread.
- `data_directory()` is asked for on the UI thread. In a test it is another one for each app, of which a thread of
  `std::thread` knows nothing.
- So is `Moment::now()`, and goes with the job. On such a thread it is neither the time of a test nor that of a
  session that is played again, and a row that the thread makes is months away from those of the screen.
- The thread ends with the last `Store`, and that with the part of the app that made it.
- Another app may show several screens of Aratu at once (`aratu docs existing-app`), and each opens the store. A
  `static` with a `Weak` for each path finds the one that is open.

## 3. The first frame

A list that is empty for one frame flickers. With a `FirstAnswer` the UI thread waits, for 12 ms at most, and for
100 ms while the app opens, as its user sees the launch screen until then:

```rust
pub fn names(&self) -> Signal<Vec<String>> {
    let names = signal(Vec::new());
    let sender = listen(move |new| names.set(new));
    let first = FirstAnswer::new();
    let (awaited, later) = (Arc::clone(&first), sender.clone());
    self.ask(move |shelf| {
        if let Err(names) = awaited.offer(shelf.names()) {
            later.send(names);
        }
    });
    if let Some(known) = first.wait(|names| sender.send(names)) {
        names.set(known);
    }
    names
}
```

With a slow disk the answer comes later all the same. Let a page tell that apart from a list without rows. In a
test `Headless::set_slow_disk(true)` makes each first answer late.

## 4. A session that is played again

`aratu replay` opens the app again and does what somebody did in it. The threads of a library work again then too,
and what they send comes in the frame in which it came. So the same jobs have to make the same values:

- What is another one each time, as a random number, goes through `from_outside`.
- What is done once for all that came at the same time, as one notice for many writes, is done for each one if
  `is_taped()` said so when the job was sent.

Both are asked on the UI thread, or in `background`.

## 5. New code in an app that runs

`aratu run` puts each new version of an app into the one that runs. The old code stays in the process, and the new
root is made before the old one is gone:

- For a moment both versions have the files of the library open.
- A `static` is there once in each version, and what the old one has does not end. Keep a store in the root of the
  app, and hand it on with `provide`.
- That goes for a library in C as well, if it is linked into the crate. SQLite is on Android, and two copies of it
  [do not know of each other's locks](https://www.sqlite.org/howtocorrupt.html#multiple_copies_of_sqlite_linked_into_the_same_application).
  With `journal_mode = WAL` the rows that one version wrote were gone in the next. With `DELETE` they stay, but the
  file breaks if both versions write at the same time, as while the old one has work left. So where
  `cfg!(debug_assertions)`, take `DELETE` and turns: a lock of a file (`flock`) around each piece of work. An app that
  is shipped has one copy, and `WAL` is right there.
