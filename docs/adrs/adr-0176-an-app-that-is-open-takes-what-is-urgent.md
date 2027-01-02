# ADR-0176: An App That Is Open Takes What Is Urgent

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

An app has an update from its next start on (ADR-0175). Many apps are never closed: somebody goes to another one and
comes back for days, and an error that costs money stays all that time. On Android an app can end itself and have the
system open it again. An iPhone has nothing for that, and an app that ends by itself looks broken.

`aratu run` changes an app that is open each time that somebody saves a file (ADR-0067): it calls `run` of the new
version, builds the interface anew, and keeps what is `saved`.

## Decision

**An app begins again in the same process**, on Android and on iOS alike. It calls `run` of the update as `aratu run`
calls that of a new library. The window, the network and all of Aratu stay, and so do `saved` and `persisted`. The patch
is as it is for a start: it adds functions and data to the program, and writes nothing over what is there.

**Only what is urgent does it by itself**: `aratu patch --urgent` marks an update in the list, and an app takes it as
soon as it is there. An app that has missed an urgent one takes the last one at once, too, as that has all that was
changed before. For any other update the app decides, with `updates::apply_now`.

**The variables of the app begin anew.** The app of the store has used them by then, and the new code may understand
what is in them in another way: two fields of a type may have changed their places, and a variable is as many zeros as
before. So an update for an app that is open has all `static`s of the crates of the app in it, and all functions that
use them. Of the 26 other examples none has one. Where the update gets larger by that, it is only made so if it is
urgent, as what comes as data is slower (ADR-0173). The names of the variables tell their crates.

**The proof tells whether an update can come at once.** It goes through all that the app comes to with the update
(ADR-0174). If it comes to a variable of the app that the program has, the update needs a start, and says so in its
file. On Android that is the case for each `thread_local!` of the app, as a thread has no room for new ones there.

**An update with another Aratu needs a start.** The interface, the threads and the window are of the one that runs. The
tool compares the version, or the sources if Aratu is in a folder, and warns whoever asked for an urgent one.

**It has to show that it runs well, as at a start** (ADR-0175). It is noted before `run` of the update is called, and
the note is gone after 5 seconds in front. If it breaks, the next start is without it, and what was urgent before it
comes back at once. `run` of the update can have put another hook for panics in the place of ours, so they are put
there again.

**What Java calls is that of the update**, so that an activity that opens later in the same process begins with it. A
function that the last update had, and this one leaves alone, is that of the store again.

## Alternatives Considered

- **Ending the process and opening the app again**, on Android. Nothing old is left then, and an update with another
  Aratu could come at once. The app is gone from the screen for as long as a start takes, about 0.4 s in the emulator,
  and iPhones would still need another way. It can be added for what needs a start.
- **All variables of the program anew.** Aratu would be there twice, one with the window and one without.
- **Asking the maker of the app which variables may stay.** Whoever gets it wrong has an app that breaks on the phones
  of others, and only there.
- **Telling the user to close the app.** It is what iPhones leave to others. Most would not.

## Consequences

Measured on 2026-12-31 with `examples/updates`, which has two cards and two buttons, as it is published, on an M4.

- An app that is open goes on with an update after 0.9 ms in the emulator of Android 17, 9 times with 0.6 to 1.3, and
  after 1.5 ms in the simulator of iOS 27.0, 17 times with 1.1 to 3.2 and once 34. In that it reads the update, calls
  `run` and builds the interface. One with more on its screen takes as long as that needs.
- An update with another text has 1.3 KB, with 7 of 6,402 functions. Its `static` begins anew, and is only used where
  the text is, so nothing more comes along for it.
- `test.sh` has the open app go on from the version of the store to an update, from that to the next one, and break by
  one that is urgent. The process is the same all along, `saved` goes on counting, and a `static` begins anew. The next
  start is that of the store, and it takes the last good update at once. All of that passed on Android 17 and iOS 27.0.
- `a_program_that_runs_goes_on_as_the_new_one_from_its_start` has a program run, takes in a patch and compares what it
  shows then with the new build from its start. It does so three times in turn, on macOS.
- A thread that the app has started itself goes on in the old version until it ends. Its functions stay in memory, as
  do those of each update that was taken: some KB each.
- A library of somebody else that keeps values of the app by their type, in a variable of its own, would give the old
  ones to the new version. Aratu keeps those of each version apart.
- No phone was tried.

## Prior Art

- [CodePush](https://github.com/microsoft/react-native-code-push/blob/master/docs/api-js.md) has three times for an
  update. The first is `IMMEDIATE`, "to install the update and restart the app immediately", and "this mode can be used
  to enforce mandatory updates": who publishes one marks it as mandatory. `restartApp` is for the app itself: "If there
  is an update pending, it will be immediately displayed to the end user." From here come `--urgent` and `apply_now`.
- [Expo](https://docs.expo.dev/versions/latest/sdk/updates/) has `reloadAsync`, which "instructs the app to reload using
  the most recently downloaded version", and warns against counting on code after it.
- [Erlang](https://www.erlang.org/doc/system/code_loading.html) changes programs that never stop: "The code of a module
  can exist in two variants in a system: current and old", and old code "can still be evaluated because of processes
  lingering in the old code". Here too both are there, and what is under way ends in the version that it began in.

## References

- [ADR-0067](adr-0067-reloading-the-app-as-a-dynamic-library.md), what happens in development
- [ADR-0174](adr-0174-a-patch-is-found-in-the-object-files-of-two-builds.md), the proof
- `crates/aratu-updates/src/again.rs`, `crates/aratu-patch/src/make.rs`, `crates/aratu-updates/test.sh`
