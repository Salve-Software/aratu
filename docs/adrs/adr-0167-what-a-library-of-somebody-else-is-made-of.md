# ADR-0167: What a Library of Somebody Else Is Made Of

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

All that needed to know how the framework works inside was a crate of this repository. `aratu-database` and others call
functions that are public and hidden from the documentation, and that change in any version (`docs/VERSIONS.md`). A
library in a repository of its own has none of them to count on.

A database is the hardest case. Its rows have to be there in the first frame (ADR-0071), a test has to be able to
make them late, and a session has to be played again as it was (ADR-0133). That took five hidden functions: whether
the app is still opening, whether the disk of a test is slow, whether the app is taped, whether it is played, and a
fact for the tape.

## Decision

**What a library needs is public, in three items.**

- `FirstAnswer<T>`: the UI thread waits for the first answer of another thread, for 12 ms at most, and for 100 ms
  while the app opens. It was the part of `aratu-database` that called four of the five.
- `is_taped()`: whether what is done at once for all that came at the same time has to be done one by one.
- `Headless::set_slow_disk(true)`: each `FirstAnswer` of a test is late.

**A slow disk is slow each time.** The first rows came later before too, but only if the thread took longer than
the test: a store that answers in some microseconds was there in the first frame. Now `offer` waits on its own
thread until the test goes on, with `settle`, `advance` or a finger.

**A library is written in a test**, `crates/aratu/tests/library.rs`: a store on a thread of its own, by public items
alone. It is a program apart, so it does not compile if one of them is gone, and it plays a session again.

**`docs/LIBRARIES.md` has the rules**, and `aratu docs libraries` prints it: one version of `aratu` for all, a thread
and its guards, the first frame, sessions, and new code in an app that runs.

## Alternatives Considered

- **Making the five functions public.** Each has a trap of its own, as what to do with an answer that was late in the
  session and is early as it is played. In one type they are used rightly once.
- **A crate for who writes libraries**, with a version of its own. It would be one more thing that an app has to have
  in the right version, for three items.
- **Leaving it to the library to wait.** `recv_timeout` is a line. But then a session that is played on a computer
  has rows in its first frame which came later on the phone, and goes another way from there.

## Consequences

- An app that uses none of it has nothing more: a type with a parameter and two functions, which are compiled where
  they are called.
- `delay_first_rows` of `aratu::database` calls `Headless::set_slow_disk`.
- What only the crates of this repository need stays hidden: how an answer of the system gets on the tape
  (`listen_outside`, `ask_outside`) is one of these, until a library asks for it.

## Prior Art

- [Building Bevy's Ecosystem](https://bevy.org/learn/quick-start/plugin-development/): what Bevy asks of plugins. The
  table of versions in a README and the few features are from there.
- [`setKeepOnScreenCondition`](https://developer.android.com/develop/ui/views/launch/splash-screen) of Android keeps
  the launch screen until a small amount of data is read from the disk. The app has to say when. Here there is a
  longest time.

## References

- [ADR-0067](adr-0067-reloading-the-app-as-a-dynamic-library.md),
  [ADR-0071](adr-0071-a-database-whose-queries-follow-the-changes.md),
  [ADR-0133](adr-0133-a-session-that-is-played-again.md)
- `crates/aratu-ui/src/first_answer.rs`, `crates/aratu/tests/library.rs`, `docs/LIBRARIES.md`
