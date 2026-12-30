# ADR-0071: A database whose queries follow the changes

**Status:** Superseded by ADR-0169
**Date:** 2026-12-22, amended 2026-12-30
**Version:** 1.2

---

## Context

An app that works without a network keeps its data on the phone and shows lists of it. Reading and
writing on the UI's thread loses frames, and after each write someone has to remember which lists
to read again.

## Decision

**SQLite, on a thread of its own for each database.** `Database` is a sender of jobs, which run in
the order they were asked for. `execute`, `query` and `transaction` return futures, and run even if
nobody awaits them. The journal is WAL with `synchronous=NORMAL`, so that a write does not wait for
the disk.

**A query can be a signal.** `database.live("select … where list = ?", move || [list.get()])` gives
the rows as a `Live<T>`, a signal of a `Vec<T>` that follows the tables and the signals of its
parameters until its scope ends.

**SQLite says which tables a statement uses.** Its authorizer is called for each table that a
statement reads or writes while it is prepared, triggers and views included. Those sets are kept by
statement. After a job, the live queries that read a table that was written run again, once for a
burst of writes, for up to 8 ms.

**Rows that are the same are not sent.** The bytes of the rows are hashed while they are read, and
the signal changes only when the hash does.

**The first rows are there on the first frame.** Asking for a live query waits for up to 12 ms,
about a frame. A list of 100 notes takes 0.26 ms. While an app opens it waits for up to 100 ms, as
until the first frame its user sees the launch screen of the system.

**What is not known is not told.** If the rows come later all the same, `is_loading` tells so, and
`is_empty` is false until the query was read, so that no page says for a moment that there is
nothing yet. A query that fails keeps the rows that it had, and `error` has the reason until it can
be read again.

**The statement can follow signals too**, since version 1.2. The closure of `live_with` returns it with its parameters,
as a filter that is turned off has one less. It takes the place of the one before: the rows stay until the new ones
are read, and are not sent if they are the same. With a second `live` a page would make its list anew, and the user
would lose their place in it.

**Who needs more than rows hears of the tables**, since version 1.2. `on_change` tells which ones were written, once
for a burst, after the live queries have run. The authorizer gave these names already, so nothing is added to a
write. It is for what is no list: an inspector, a server that has to be told, a layer on top with queries of its own.

**Rows become structures by `serde`**, the columns by name, with JSON inside a column for lists and
structures. The migrations are scripts in a constant, and `user_version` counts those that ran.

**The library is the system's on Apple platforms**, and ours on Android, which has none for apps to
link. There it is built for size and without what no app of ours can use.

## Alternatives Considered

- **`sqlite3_update_hook`.** It reports rows of the tables a statement changed, but not a `DELETE`
  without `WHERE`, nor which tables a query reads.
- **A query builder or an ORM.** SQL is known by more people, and checks of types at build time need
  a database during the build.
- **Comparing the rows as values** needs `PartialEq` on every structure and a copy of the last rows.
- **A closure for the statement and another one for the parameters.** Both would have to agree on which filters are
  on, at each change.
- **Triggers that note what was written**, for a layer outside of this crate. Each write would cost more.
- **A pool of connections.** WAL allows reads during a write. Nothing measured needs it.
- **`Signal<Option<Vec<T>>>`** for rows that are on their way. Each reader would have to unwrap it,
  and a list would not take it.
- **Waiting for as long as it takes.** A migration of a large table can take seconds, and the system
  ends an app that does not answer.

## Consequences

On an M4, `--release`: 10,000 inserts in a transaction take 11.9 ms, and one insert 23.8 µs. Opening
and reading 100, 1,000 and 10,000 notes take 0.26, 0.39 and 1.56 ms. A write reaches a live list of
100 rows in 25.6 µs.

Nobody pays for version 1.2 who does not use it: timed in turns with the one before, 16 times each, an insert and a
write that reaches a list take as long as they did.

SQLite adds this much to an app for Android, by how it is built:

|                                                         |   MB |
| ------------------------------------------------------- | ---: |
| For speed                                               | 1.82 |
| `-O2`                                                   | 1.59 |
| `-Os`                                                   | 1.16 |
| `-Os`, without full-text search, R-trees and statistics | 0.97 |
| `-Oz`, without them                                     | 0.85 |

The tool uses the fourth. An app that needs full-text search has to build it by itself.

- A live query runs whole again after any write to its tables. A list of 100,000 rows should have a
  `limit`.
- A function that takes a `Signal<Vec<T>>` does not take a `Live<T>`. The signal is `*notes`.
- An app whose disk is slow opens up to 100 ms later than it could, and is whole when it does.

## Prior Art

- [Compile-Time Authorization Callbacks](https://www.sqlite.org/c3ref/set_authorizer.html) of
  SQLite: made to refuse what a statement may not do. Here they tell what it reads.
- [Observable queries](https://developer.android.com/training/data-storage/room/async-queries) in
  Room, and `ValueObservation` in [GRDB](https://github.com/groue/GRDB.swift): queries that give new
  values as their tables change.

- [`InvalidationTracker.Observer`](https://developer.android.com/reference/androidx/room/InvalidationTracker.Observer)
  of Room is given the set of the tables that changed, by name.
- [`tableUpdates`](https://drift.simonbinder.eu/dart_api/streams/) of Drift is a stream of them. What a statement
  that is written by hand reads has to be told there.

## References

- [ADR-0061](adr-0061-futures-on-the-uis-thread.md),
  [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md)
- `crates/aratu-database/`, `crates/aratu-cli/src/sqlite.rs`, `examples/notes/`
