# ADR-0071: A database whose queries follow the changes

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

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
a `Signal<Vec<T>>` that follows the tables and the signals of its parameters until its scope ends.

**SQLite says which tables a statement uses.** Its authorizer is called for each table that a
statement reads or writes while it is prepared, triggers and views included. Those sets are kept by
statement. After a job, the live queries that read a table that was written run again, once for a
burst of writes, for up to 8 ms.

**Rows that are the same are not sent.** The bytes of the rows are hashed while they are read, and
the signal changes only when the hash does.

**The first rows are there on the first frame.** Asking for a live query waits for up to 12 ms,
about a frame. A list of 100 notes takes 0.26 ms, and an app does not flash an empty list.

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
- **A pool of connections.** WAL allows reads during a write. Nothing measured needs it.

## Consequences

On an M4, `--release`: 10,000 inserts in a transaction take 11.9 ms, and one insert 23.8 µs. Opening
and reading 100, 1,000 and 10,000 notes take 0.26, 0.39 and 1.56 ms. A write reaches a live list of
100 rows in 25.6 µs.

SQLite adds this much to an app for Android, by how it is built:

|                                                         |   MB |
| ------------------------------------------------------- | ---: |
| For speed                                               | 1.82 |
| `-O2`                                                   | 1.59 |
| `-Os`                                                   | 1.16 |
| `-Os`, without full-text search, R-trees and statistics | 0.97 |
| `-Oz`, without them                                     | 0.85 |

The tool uses the fourth. An app that needs full-text search has to build it by itself.

A live query runs whole again after any write to its tables. A list of 100,000 rows should have a
`limit`.

## References

- [ADR-0061](adr-0061-futures-on-the-uis-thread.md),
  [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md)
- `crates/aratu-database/`, `crates/aratu-cli/src/sqlite.rs`, `examples/notes/`
