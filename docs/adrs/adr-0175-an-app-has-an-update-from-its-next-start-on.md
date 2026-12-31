# ADR-0175: An App Has an Update From Its Next Start On, and Goes Back by Itself

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.3

---

## Context

What changed in an app can come as data (ADR-0173), in a file of its own (ADR-0174). It still has to get to the phones.
An update can be wrong too, and then it is worse than what it corrects: an app that breaks as it opens never opens
again, and cannot fetch another update either. Aratu has no server for them, but whoever makes an app has a place for
files.

## Decision

**There is nothing to call.** An app takes updates with `features = ["updates"]`, and with an address and a key in
`Cargo.toml`. `aratu build` keeps what a later build is compared with. `aratu patch` makes the update, which is two
files for the address.

**An update is there from the next start on**, before the first function of the app runs. The app does not change while
somebody is using it, nothing of the old version is left in memory, and no part of an app has to be written for it.
What is urgent can come sooner (ADR-0176, version 1.3).

**An app looks for one by itself**, 5 seconds after it opened, and when somebody comes back to it after half an hour.
It asks for a small list that has the number of its build in its name. An address without one says that there is
nothing. All of this is done by a thread of its own, as the app has frames to draw.

**A start is noted before the update does anything, and the note is removed when it went well**: once the app was in
front for 5 seconds. Two starts that never got there, or one that panicked, are enough: the app is again what the store
gave out, and never takes this update again. The next one is tried.

**A start that shows nothing does not count.** The system starts an app to draw a widget, for a message or ahead of
time, and ends it as it likes. Somebody opens an app and leaves it at once. Such a start takes its note back and leaves
those before as they were. Counting them would undo updates that are right, and nobody would ever hear of it.

**Not everybody gets it at once.** Each app is one of a hundred by chance, and stays that. The list says how many of
them take an update. `aratu updates share` changes it, and `aratu updates withdraw` has those who took one go back at
their next start. Who works on the app has it before anybody else, with `updates::take_early`.

**Only who has the key can change an app.** The other half of it is in the app, which looks at the signature of an
update at each start. The list is signed as well, and says when it was made: an app takes none that is older than the
last one it saw.

**A crash is told with the number of the update and with its functions** (ADR-0171). Who makes an app has to know
whether the version of the store broke or its third update, and where. The app goes back at once, so it is the one of
the store that tells it. `aratu patch` keeps the names of the functions.

**What the store gave out and its update share a few numbers.** The first one takes in the second, and that can have
another version of Aratu, which keeps its things in another way. So they only tell each other how the app began, where
its program is, and which function knows the calls of the update. The name of these numbers and their order never
change, and there is room for three more.

**An update gets on with what the app has kept**, or it is not made. A value of `persisted` is read by the app of the
store and by its updates, in both directions, as a phone can go back. A type of Rust does not say what it can be read
from. So while the tests of an app run, each value that they keep is tried in other forms: with a field less, with
another one, with another kind of value in each place. `aratu build` keeps what comes of that beside the build. `aratu
patch` has the new code read what the tests kept then, and looks whether that of the store takes what they keep now.

**An app of `cargo` or `aratu run` takes none**, and neither does a test. `updates::arrive` and `updates::run_with`
have a test show what an app says about them.

## Alternatives Considered

- **Taking each update in as somebody comes back to the app**, or at once. The app would begin again under their hands
  for a text that can wait.
- **Asking the app whether it runs well**, by a function that it has to call. Whoever forgets it has each update go
  back.
- **Only a server of ours**, as the others have. It would know more, as how many apps took an update. It would also have
  to be paid and trusted, and the apps would stop getting updates with it. A platform can come later, as one address
  among others.
- **Looking at the signature only as an update arrives.** It saves about 0.1 ms at each start. Whoever finds a way to
  write one file into the folder of an app could then change it for good.
- **Asking the types what they can read**, by a macro or from the names in the code. A type can read itself by a
  function that somebody wrote, and an attribute can change its form. Only reading tells.
- **Waiting for the list before the app opens.** Everybody would wait for the network at each start.

## Consequences

Measured on 2026-12-31 with apps as they are published, on an M4: in the emulator with Android 17 and in the simulator
with iOS 27.0. No phone was tried.

- An app that takes updates and has none opens 0.03 ms later. With one of 20 KB it is 0.5 to 2.7 ms on Android and 0.7
  to 1 ms on iOS. About half of that is the note, and a fifth the signature. How long Android takes to show the app is
  the same, within what it varies.
- A small app gets 257 KB larger on Android, of 3.8 MB, and 258 KB on iOS, of 3.5 MB. The interpreter takes 118 KB of
  that. An app without the feature is what it was.
- `test.sh` has the example take an update, go back from one that ends it twice and from one that panics once, and lose
  one that is withdrawn. After the panic it finds the function of the update by its name in what the app tells. All of
  that passed on both.
- An SDK that reports crashes knows nothing of an update. It shows the interpreter where a function of that was.
- Who took an update, and who went back, is told to nobody. An app can tell its own server, by `updates::running()`.
- Of what an app keeps, only that is looked at which is `persisted` in one of its tests. An app that ships has nothing
  of this, and `aratu build` takes longer by those tests.
- An iPhone and the review of Apple are still to be tried.

## Prior Art

- [CodePush](https://github.com/microsoft/react-native-code-push/blob/master/docs/api-js.md) for React Native applies
  an update "the next time the app restarts", and goes back unless the app calls `notifyAppReady`: "otherwise CodePush
  will treat the update as failed and rollback to the previous version when the app next restarts". From here come both
  the next start and the way back. Here the app has nothing to call.
- [Expo](https://docs.expo.dev/eas-update/error-recovery/) goes back by itself, "to an older update, whichever one was
  most recently launched successfully", if an error comes within 10 seconds of what the app shows first. It also gives
  an update [to a part of the users](https://docs.expo.dev/eas-update/rollouts/): with 10 percent it "will only be
  available to 10% of your end users".
- [Shorebird](https://docs.shorebird.dev/code-push/guides/patch-signing/) lets an app look at the signature once, or
  "every time the app launches the patch". Here it is always the second.
- [The Update Framework](https://theupdateframework.io/docs/security/) names what can be done to an app with files that
  were once right, as to show it some "that are older than those the client has already seen". From here comes the time
  in the list.
- [Firebase](https://github.com/firebase/firebase-ios-sdk/blob/main/FirebasePerformance/Sources/AppActivity/FPRAppActivityTracker.m)
  leaves out the starts that an iPhone makes ahead of time as it measures: "When an app is prewarmed, Apple sets env
  variable ActivePrewarm to 1". From here comes how such a start is known.

- [The registry of schemas](https://docs.confluent.io/platform/current/schema-registry/fundamentals/schema-evolution.html)
  of Confluent calls a change backward compatible if "consumers using the new schema can read data produced with the
  last schema", and forward compatible if "consumers using the last schema" can read what the new one wrote. From here
  comes that both directions are looked at.

## References

- [ADR-0171](adr-0171-what-broke-an-app-is-told-to-its-next-start.md), which also counts 5 seconds after an app opened
- [ADR-0176](adr-0176-an-app-that-is-open-takes-what-is-urgent.md), for what cannot wait for a start
- `crates/aratu-updates/src/start.rs`, `crates/aratu-updates/src/proof.rs`, `crates/aratu-updates/src/look.rs`,
  `crates/aratu-updates/test.sh`
