# ADR-0171: What Broke an App Is Told to Its Next Start

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.1

---

## Context

An app that breaks on the phone of somebody else is told to nobody. An SDK for crashes hears of it, but is loaded once
the app is at rest (ADR-0142), so it is not there for the first seconds. An app that always breaks as it opens looks
as if nobody used it, and that is the error that matters most (#31).

An app can do something about it, but has to know a lot for that: a hook for panics, a file that is written while
everything falls apart, what each system tells of a process that is gone, and how addresses become names again.

## Decision

**`on_crash` gives the app what broke it**, in `run`, before `aratu::run`. The app decides what becomes of it: it goes
to its server, to an SDK or to the screen. Aratu sends nothing. An app without `on_crash` has nothing of it.

**It is told at each start until somebody has it.** The function of the app returns whether it arrived, so a phone
without a network tries again at the next start. Only the last crash is kept.

**An app that broke within 5 seconds waits for it**, for 3 at most, before it opens the next time. It would break again
otherwise before anything is sent. It waits only at the first start after that, so somebody without a network has one
slow start and not many.

**An app opens in any case.** If its function for this breaks too, neither of the two crashes is told any more, or the
app would break at each start from then on. One that never comes to an end is begun at three starts, and at none after
that.

**Of a panic there is the file and the line, the calls that led to it, and when it was**, with the versions of the app
and of the system. The calls are addresses, as an app that ships has no names. They are written as Android writes
them, with the number of the build, so `aratu symbolicate` puts the names into the text of a crash. An app that ran
with an update (ADR-0175) tells which one after its version. The functions of that are written as those of the build
that they are from.

**Nothing of the user is in it.** What a panic said is kept only if it is written in the code as it is. A text with
values, as that of an index or of `unwrap`, is left out: a value can be what somebody wrote.

**What was no panic is told as far as the system knows it.** Android says how the last process ended: by a signal in
native code, by an exception in Java, without an answer, or without memory. An iPhone says nothing, so a small file is
there while the app is in front, and one that is found at the next start is of an app that ended without a word. An
update, another version of the system and a phone that was started again are left out, since they end an app too. Android is only asked
at the first start of a process, as an app can open again in the same one.

## Alternatives Considered

- **A function that returns the last crash**, once. It is less to explain, but an app that breaks as it opens would
  lose it again each time, and so would one without a network.
- **Handlers for signals**, as the SDKs have them. Two of them get into each other's way, and one that is wrong hides
  the crash from the system too.
- **MetricKit** on iPhones has the calls of a crash in native code as well. It is another framework to load, and what
  it tells comes at a time of its own. It can be added without a change for an app.
- **JSON for the file**, as for `persisted`. It took 17 KB of code more than seven lines of text.
- **The words of each panic**, with a note that they may be private. An app would send them without a look.

## Consequences

- An app for Android with `persisted` becomes 33 KB larger with `on_crash`, 0.8 %. In 11 starts in an emulator the call
  took 0.03 to 0.3 ms.
- `Option::expect` and an index have no text in a report. Their line says which one it was.
- On a computer only panics are told.
- In development an iPhone is not asked how the app ended, as the tool ends it all the time.
- What ended an app while nobody saw it is kept for the next start that somebody sees.

Tried on 2026-12-30 with an app as it is published, in the emulator with Android 17 and the simulator with iOS 27.0. A
panic 2.5 s after the start was told by a request before the app opened again, 0.37 s later than without it, and
`aratu symbolicate` found its function and its line. Without a server the app opened, and told it at the start after
that. A process that was killed while it was in front was told on both, and a signal 11 on Android. An app that was
left was not. An app whose function for this broke was gone once more, and then opened. No phone was tried.

## Prior Art

- The SDK of Sentry for Android
  [waits up to 5 s](https://github.com/getsentry/sentry-java/blob/main/sentry-android-core/src/main/java/io/sentry/android/core/SentryAndroidOptions.java)
  as it starts, if the app broke as it opened. From here comes the start that waits.
- Crashlytics [sends a report on the main thread](https://github.com/firebase/firebase-ios-sdk/blob/main/Crashlytics/Crashlytics/Controllers/FIRCLSReportUploader.m)
  "when the app is in a crash loop".
- Facebook found out [by elimination](https://engineering.fb.com/2015/08/24/ios/reducing-fooms-in-the-facebook-ios-app/)
  which starts follow an app that had no memory left: no update, no crash, no user who closed it, no phone that was
  started again. The file for iPhones is made after that.
- Android keeps [`ApplicationExitInfo`](https://developer.android.com/reference/android/app/ApplicationExitInfo) of
  each process since version 11, the oldest that Aratu supports.

## References

- [ADR-0072](adr-0072-packing-for-the-stores-without-their-build-systems.md),
  [ADR-0142](adr-0142-sdks-of-others-loaded-after-the-first-screen.md),
  [ADR-0170](adr-0170-an-error-of-aratu-is-reported-from-the-terminal.md)
- `crates/aratu-system/src/crash.rs`, `crates/aratu-cli/src/symbols.rs`
