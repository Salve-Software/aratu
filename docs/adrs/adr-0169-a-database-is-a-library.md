# ADR-0169: A Database Is a Library

**Status:** Accepted
**Date:** 2026-12-30, amended 2026-12-31
**Version:** 1.1

---

## Context

`aratu-database` was SQLite on a thread of its own, with queries that follow the tables (ADR-0071). It took SQL that
is written by hand. An app that keeps much asks for more: tables that are described once, migrations that follow from
them, queries that the compiler checks, a file that is encrypted, rows that a server gets. All of that belongs to
one another, and none of it to what draws a screen.

As a layer on top of the crate it would be a second database beside the first: two ways to write a row, two kinds of
errors, and an app that has to know which of them has its file open.

The crate had a price here too. It was the only one that compiled C, so the lints for Linux needed a compiler of
Android on a Mac. In development the tool had to run as the linker of Android apps, to show SQLite, which the library
of the framework hides, to the library of the app.

## Decision

**Aratu has no database.** The feature `database`, `aratu::database` and its crate are gone. An app takes a library, as
it takes one for anything else that is in no screen. What such a library needs of the framework is public
(ADR-0167), and was the first thing to be made: `aratu-database` itself used nothing else at the end.

**What an app keeps by itself stays**: `persisted` for settings, drafts and lists of some hundreds, `secret` for
tokens, and files. The examples `notes` and `logbook` were made with the database, and are shorter with `persisted`.
All of a list is made into JSON at each change, on the thread of the screen. By `serde_json` alone on an M4 that is
0.02 ms for 100 notes with 23 KB, 0.15 for 1,000 and 0.8 for 5,000, and a phone takes several times as long. From
there on a list wants a database.

**The tool still builds SQLite for its size** if any crate of an app brings it to Android: 0.97 MB instead of 1.82
(ADR-0071). It is in the library of the app then, so nothing has to be shown to anybody. Since version 1.1 the same
options go for iOS and the desktop: a library for iOS with `rusqlite` has 1.22 MB instead of 1.40, and a table that
one system does not know, as an R*Tree, is told on the first and not on the second. An app that wants more of SQLite
sets `LIBSQLITE3_FLAGS` in the place of the tool.

## Alternatives Considered

- **Both**, with the crate below and the library above it. The library would follow each version of the framework for
  something that the framework itself does not need.
- **All of it as a part of Aratu.** Whoever brings another database would have one more than they want in the
  documentation, and each correction of SQL would be a version of the framework.
- **One more version with both**, the crate as `#[deprecated]`, as `VERSIONS.md` promises. The promise is not kept this
  one time: the first version came out a day before, and an app can keep the crate as its own (below).

## Consequences

- An app that uses `aratu::database` has to change with 0.2.0. It can take a library, or
  [the crate as it was last](https://github.com/Salve-Software/aratu/tree/8827c2be8e0aa02b6ecda30f6495038ed9b238d4/crates/aratu-database)
  as one of its own: with `aratu` and its feature `system` in the place of `aratu-ui` and `aratu-system`, all of its
  tests pass. The file on the phone stays as it is.
- In development on Android each new version of the code brings a copy of SQLite. With the crate as it was, the rows
  that one version had written were gone in the next, and with `journal_mode = DELETE` they were all there: four
  reloads each, in the emulator with Android 17, on 2026-12-30. While the crate was in the library of the framework
  there was one copy for all versions. `docs/LIBRARIES.md` tells it to who writes a library.
- Six crates are gone from `Cargo.lock`, and nobody who builds the framework waits for SQLite.
- The explorer says of any library what it said of the database: that a page calls a list empty before it was read.
- A session has the files of an app as before, so also those of a database.

## Prior Art

- [`AsyncStorage`](https://reactnative.dev/docs/asyncstorage) was a part of React Native and was removed from it. Its
  page sends who needs one to the packages of the community.
- Flutter has no database either: [Persist data with SQLite](https://docs.flutter.dev/cookbook/persistence/sqlite), in
  its own documentation, is about the package `sqflite`.

## References

- [ADR-0071](adr-0071-a-database-whose-queries-follow-the-changes.md), which this one replaces, and
  [ADR-0167](adr-0167-what-a-library-of-somebody-else-is-made-of.md)
- `docs/LIBRARIES.md`, `crates/aratu-cli/src/sqlite.rs`
