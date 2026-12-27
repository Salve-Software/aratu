# ADR-0061: Futures on the UI's thread, and work on others

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

Signals live on one thread and take no locks (ADR-0006). An app that read a file, asked a server or
searched a large list had nothing to do it with: it could hold the thread that draws, or start a
thread of its own and look at a channel in every frame. Only decoded images came back from other
threads, by a waker the shell gave to nobody else.

That waker asked for a frame. A piece of news that changed nothing on the screen was drawn all the
same, and one that needed three steps in a row took three frames.

## Decision

**`spawn` runs a future on the thread of the UI** (`task.rs`), where it holds signals and elements as
any closure does. A task goes with the scope or the effect it is asked in, as `after` does. When that
ends or runs again the future is dropped where it stands. What it creates after a wait is owned by
that scope too. An effect that spawns therefore leaves its last search behind when it runs for the
next letter, and one that sleeps first waits for a pause in the typing:

```rust
effect(move || {
    let words = words.get();
    spawn(async move {
        sleep(Duration::from_millis(150)).await;
        found.set(background(move || search(&words)).await);
    });
});
```

**A step runs in a batch, and is not followed.** The effects run once, whatever the step changed. What
it reads is no dependency of the effect it was spawned in, as no step runs inside `spawn` itself.

**`background` gives a closure to another thread** (`background.rs`) and what it returns to who awaits
it. It starts at once, so that two are done at the same time. Dropped before a thread took it, it is
never begun. The threads are up to 32, for much of such work waits for a disk or a network. They
come as there is work and leave after five seconds without any.

**A wake is an input, not a frame** (`Input::Woken`). Any thread rings a task's bell, which puts it
among the ready and wakes the shell if it was the first there. The shell hands the app the input, the
ready ones take a step, and a frame comes only if the scene changed. An app out of sight, where no
frame comes, gets it for its timers as well.

**Any future goes on here that needs no reactor of its own**, as one that waits for a channel does. A
client that brings a runtime has it on a thread of the app's, or inside `background`.

**A headless app settles once this work is done too**, and the clock it moves is the one that `sleep`
and everything else in the UI goes by.

## Alternatives Considered

- **tokio as the runtime.** Every app would carry its reactor, its timers and its pool, and many ask
  a server a few times a minute. An app that needs it may bring it.
- **`async-executor`, `async-task` and `blocking`.** They are small and good, and made for futures
  that move between threads. Ours stay on one, and belong to a scope.
- **Signals that are set from any thread.** Every read would take a lock, or a frame would see values
  from two moments.
- **A `resource` made of a key and a function.** It is the effect above with fewer words. It may come
  on top of this.
- **The threads that decode images, shared (ADR-0025).** Those are at most four, for each holds a
  decoded image in memory. One that waits for a server would hold up a list of pictures.

## Consequences

The text field of `examples/search` finds what is typed in 100,000 names. The search takes 1.8 to 2.6
ms, in none of which the app waits: it takes 0.03 ms to show a letter that was typed, and 0.05 to
show what was found. MacBook M4, macOS 26.6.2, `--release`, without a window.

| | |
| --- | ---: |
| `spawn` and drop of a finished task | 155 ns |
| A step of a task | 122 ns |
| To another thread and back, one after the other | 7.3 µs |
| The same for 20,000 asked for at once | 3.7 µs each |

A task that computes holds the frame as any code of the app does. Nothing stops work a thread began.
What it returns is dropped if nobody awaits it any more.

A future is dropped wherever its scope ends, also between two waits that belong together. What has to
be done whole goes in one `background`, or in a task spawned outside of any scope, as in a tap.

Tasks do not outlive the process, which phones put to sleep soon after the app leaves the screen.

32 threads that all compute are more than any phone has cores. The app that asks for that waits
longer for each.

## Prior Art

- [`task`](<https://developer.apple.com/documentation/swiftui/view/task(name:priority:file:line:_:)>)
  in SwiftUI, and [`LaunchedEffect`](https://developer.android.com/develop/ui/compose/side-effects)
  in Compose: work that is cancelled as what asked for it leaves the screen.
- [Notes on structured concurrency](https://vorpus.org/blog/notes-on-structured-concurrency-or-go-statement-considered-harmful/),
  by Nathaniel J. Smith: why a task should not outlive the block that began it.

## References

- [ADR-0006](adr-0006-fine-grained-signals-instead-of-tree-diffing.md),
  [ADR-0013](adr-0013-mounting-after-the-screen-is-up.md),
  [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md)
- `crates/aratu-ui/src/task.rs`, `crates/aratu-ui/src/background.rs`, `examples/search`
