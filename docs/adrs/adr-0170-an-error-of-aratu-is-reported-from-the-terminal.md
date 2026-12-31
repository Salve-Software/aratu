# ADR-0170: An Error of Aratu Is Reported from the Terminal

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

An app in development may break in the code of the framework. Whoever writes the app sees a panic with a line that is
not theirs, looks for a way around it, and goes on. Nobody who could correct it hears of it. To report it they would
have to find the repository, and to think of the versions, the phone and the calls.

`aratu run` hears of each panic already, as it goes into the file of the session (ADR-0133).

## Decision

**The tool says whose error it is.** A panic is one of Aratu if its line is in the folder that cargo has the framework
in. The terminal tells that line, and that `b` and Enter report it. A panic of the app is told as before.

**A page of GitHub opens, filled in**, with what the panic said, its line, the calls that led to it, and the versions
of Aratu, of the phone, of the computer and of Rust. Whoever runs the app reads it and sends it, or closes it. GitHub
asks for the login. The tool sends nothing by itself.

**The names of an app are not in it.** Of the calls only those of Aratu have a name, without the types that they were
made for, and the rest is `…`. A line has no folder of the computer. What the panic said is there as it was, since it
is half of the report, and the form asks to look at it first.

**It gets the label `found in development`** by a form of the repository, `.github/ISSUE_TEMPLATE`. GitHub takes a label
in an address only from who may set labels, and that of a form from everybody.

**An error that is known opens its issue.** The tool asks GitHub for issues with the same file, needs no login for that,
and takes one that names the same line.

**The tool reports itself too.** If it breaks nobody can type a key any more, so it prints the address.

## Alternatives Considered

- **An issue that opens by itself**, by `gh` or a token. An issue is public, and what a panic said may have a name or a
  text of the app. An error in a loop would also open one after the other.
- **`gh issue create` after a question.** Few have `gh`, and the page asks for a login where there is none.
- **All in the body of a blank issue.** It would have no label, and one long text in the place of fields.
- **Asking at once, and waiting for the answer.** `aratu run` goes on to build at each save, and an agent that runs it
  has nobody who answers.

## Consequences

- An error that an app makes and Aratu notices, as one key with two types, is in a line of Aratu too. The terminal
  says so: "if what it says is nothing that your app can change".
- Only a panic on the thread of the app is told. One on a thread for work, and a crash in C or in the system, are not.
- The calls are only looked up for an error of Aratu, which takes a moment on a phone.
- The form works once it is in `main`, and an older tool does not know of it.
- An app that is shipped has nothing of this. What it hears of its own crashes is in
  [ADR-0171](adr-0171-what-broke-an-app-is-told-to-its-next-start.md).

Tried on 2026-12-30 with an app that gave one key two types, in the emulator with Android 17: the terminal told the
line, the page had all of the fields, and no name of the app was in them.

## Prior Art

- The tool of Flutter does the same when it breaks itself:
  [`github_template.dart`](https://github.com/flutter/flutter/blob/master/packages/flutter_tools/lib/src/reporting/github_template.dart)
  makes the address of a new issue, filled in, and leaves out paths and arguments.
- The compiler of Rust has [a template of its own](https://github.com/rust-lang/rust/blob/main/.github/ISSUE_TEMPLATE/ice.md)
  for its internal errors, which sets the labels.
- [`human-panic`](https://docs.rs/human-panic/latest/human_panic/) writes a report of a crash to a file and asks for it
  to be sent. It says why it collects nothing by itself: privacy.

## References

- [ADR-0067](adr-0067-reloading-the-app-as-a-dynamic-library.md), [ADR-0133](adr-0133-a-session-that-is-played-again.md)
- `crates/aratu-dylib/src/crash.rs`, `crates/aratu-cli/src/report.rs`, `.github/ISSUE_TEMPLATE/found-in-development.yml`
