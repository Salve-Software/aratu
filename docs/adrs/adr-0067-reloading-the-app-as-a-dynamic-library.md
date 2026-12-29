# ADR-0067: Reloading the app as a dynamic library

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

A change in the code of a screen has to be seen at once. React Native and Flutter do it in less than
a second and keep the app where it was. With Rust, a small app took 0.42 s to build again on the
M4, and on the Android emulator 3 s more to pack, install and open. Then it was at its first screen
again, and whoever changed the third one had to go back there after every save.

## Decision

**In development the framework is a dynamic library.** `aratu-dylib` contains all of it, and the
`dynamic` feature of `aratu` links it. The library of the app then has only the code of the app:
0.5 MB on macOS and 1.2 MB on Android, built in 0.28 s.

**`aratu run` sends that library to the running app**, over a socket. The app writes it to a file,
opens it and calls its entry point, the same `run` function that started the app. When an app is
already running, `run` replaces the root element instead of opening a window. The window, the GPU,
the fonts and the decoded images belong to the framework, so they stay.

**State is kept by the same mechanism that survives the end of the process** (ADR-0047). `saved`
takes any type of `serde`, and `Stack::saved` keeps the open screens. The value goes through JSON,
so a type that changed is read again or starts anew, and is never misread. An app that keeps its
place when it is reloaded also keeps it when Android ends it in the background.

**A version that panics does not replace the running one** if it panics when it builds its root
element. If it panics later, while it is mounted, the message is shown on the screen.

**Libraries are never closed.** The running app can have closures and values of any version.

**What the app cannot take restarts it:** another version of the framework, `Cargo.toml` and Java.

## Alternatives Considered

- **Only restarting the app.** It is simple, and quick enough on macOS, but it loses the place, and
  phones install the app every time.
- **Patching the process**, as `subsecond` of Dioxus does, by linking the new objects against the
  addresses of the running ones. It replaces single functions and works with static linking. Here a
  component runs once and leaves its closures behind (ADR-0006), so its screen has to be mounted
  again anyway.
- **The app with the framework inside, in every version.** Each one would bring its own window, its
  own GPU state and Objective-C classes with names that are taken.
- **Keeping every signal by its place in the source.** Nothing in Rust tells whether a type still
  has the same layout, so a value of the old code could be misread by the new one. For the types of
  the standard library it would be safe, and it is not done yet.

## Consequences

From the save to the new screen, with a small app on the M4: 0.4 to 0.5 s on the Android emulator
and on the iOS simulator, and 0.7 s on macOS. There, 0.3 s of it is the system checking a library
that it sees for the first time.

The first build for each platform takes 25 to 50 s. It has a target directory of its own,
`target/aratu`, with 640 to 930 MB per platform, so that it does not wait for the builds of an
editor.

Statics and thread locals of the app start again in each version. Signals that are not `saved` do
too.

A physical iPhone refuses a library that is not in the app it installed, so there the app will have
to restart. This was not tried.

## Prior Art

- [Dynamic linking](https://bevy.org/learn/quick-start/getting-started/setup/#dynamic-linking) in
  Bevy: in development the engine is a library of its own, and only the game is linked again.
- [So you want to live-reload Rust](https://fasterthanli.me/articles/so-you-want-to-live-reload-rust),
  by Amos: what keeps a library of Rust from being unloaded. Here none is.
- [Hot reload](https://docs.flutter.dev/tools/hot-reload) in Flutter, which keeps the state of the
  app, and [`subsecond`](https://docs.rs/subsecond/latest/subsecond/) of Dioxus, one of the
  alternatives above.

## References

- [ADR-0006](adr-0006-fine-grained-signals-instead-of-tree-diffing.md),
  [ADR-0047](adr-0047-the-apps-life-and-what-it-keeps.md)
- `crates/aratu-dylib/src/client.rs`, `crates/aratu-ui/src/root.rs`, `crates/aratu-ui/src/saved.rs`,
  `crates/aratu-cli/src/run.rs`, `crates/aratu-cli/src/session.rs`
