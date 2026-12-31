# ADR-0142: SDKs of Others, Loaded After the First Screen

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.3

---

## Context

Push notifications, a chat with support, reports of crashes and numbers of use come from companies, as
libraries for iPhones that they compiled. They come as an `.xcframework`: a folder with the same library
for each system, signed by who made it. Some are dynamic frameworks, which go in the app. Others are static
libraries, which become a part of its executable. An extension, such as the one that changes a notification
before it is shown, or a widget, is one more program in the app.

`aratu build ios` put none of that in an app (ADR-0072). It could be added afterwards, to an app for the
simulator. One for the App Store is signed and packed by then, and each part has to be signed before what is
around it.

The usual way has a cost, too. What an app is linked to is loaded before its first line. An app with three
common SDKs took five times as long to show its first screen as one without them, although it used none of
them there.

## Decision

### The app names them, and the tool does the rest

`frameworks`, `extensions`, `files` and `entitlements` are lists of paths under
`[package.metadata.aratu.ios]`. Those of a dependency are joined to those of the app, so a crate that wraps an
SDK brings it. `aratu run` and `aratu build` do the same with them. What was made is kept, and is made again
when a file, the version of the app or the tool changes.

### No framework is linked to the app, and `load_framework` loads one

It waits until the app stands still, wherever it is called, and then loads on a thread of its own. The app has
no trace of the framework for the system to follow, only the place where to look for it. In a test and on other
systems it is an error, which the app has to deal with anyway.

### Not after the first frame, but once the app stands still, since version 1.1

The loader of the system has one lock. The first frame may be of a logo, and what the next screen asked of the
loader waited until the framework was there. Now `settled` ends once

- the app has been active for two seconds,
- the screen has been the same for a third of a second, and no finger is on it,
- no animation with an end is under way, and no request, picture or other work,
- no call is due in the next two seconds, as one that ends a logo,
- nobody writes in a field, since version 1.3: nothing moves between two letters, but the next one is about to
  come, and would wait for the loader.

It looks three times a second, and has to find this twice in a row. After 10 seconds it waits no longer, as some
apps always move. Only for who writes it does, until they pause for two seconds, as a chat may have its field
open all the time. An app can wait for it too, with what it starts by itself.

It is two seconds because of iOS: a second and a half after the start of each app it reads a setting on the main
thread, and asks the loader for it.

### At once when the user asks for it, since version 1.2

Who taps "Chat" in the third second, or opens the app by a notification of the chat, cannot wait until the app
stands still. `load_framework_now` begins at once. It ends all the waits for the same framework, and lets those
go on first, in the order in which they came, so what sets the SDK up runs before what opens it. The others wait
as before. Both are asynchronous, so the app can show that something is coming.

An app has to say which one it means. A class of the SDK that is named too early still ends the app: a framework
that loads itself at its first use would do so on the main thread, where nothing moves until it is there.

### One at a time, and nobody goes on while another is loaded, since version 1.3

Most SDKs are started on the main thread as soon as they are there. Each was loaded on a thread of its own, all
at once, so the start of the first one stood still for the loader, and the app with it, until the others were
there too. Now they are loaded in the order in which the app asked for them. Before each one the app has to be
at rest again, so its user is disturbed by one at most, and an SDK that was just started has some time by itself.

What is asked for by `load_framework_now` goes before all that waits. It may come while another one is being
loaded, and that one then waits with its start until both are there.

The parts of an app that bring an SDK do not have to know of one another for this. The first that is asked for
is the first to be started, so an app asks first for the one that reports crashes.

### Static libraries become one framework

A static library can only be loaded late if it is a dynamic one. The linker makes it, from all the libraries in
a folder at once, as they need one another. It drops what nobody can reach and the names that nobody can ask
for: two parts of Firebase are 3.1 MB, and were 7.0 MB.

Nobody writes a list of what they need of the system. The compiler left it in the libraries themselves. For one
that was compiled without, the tool links again with all the public frameworks of the system, and the linker
keeps those that are used.

### Swift goes in a folder

An SDK that is only for Swift cannot be called from Rust, and neither can a widget be drawn again. A folder
with sources is compiled as a framework, and an extension from a folder with sources and an `Info.plist`, with
the compiler of Xcode and without a project. The names of values that Xcode writes in an `Info.plist` are
filled in, so a target of another app can be copied as it is.

### Everything is signed from the inside out

First the frameworks, then the extensions, then the app. Each extension has an identifier of its own, and so a
profile of its own: `ARATU_PROVISIONING_PROFILE` takes several, and the tool finds the one for each.

An app claims what its file of entitlements asks for, and no longer all that its profile allows. The tool stops
if the profile does not allow it, with its name. For the simulator the same file goes in a section of the
executable, whose name changes with what is in it, as cargo does not link again for a file.

### The App Store hears who made each SDK

It asks for the signatures of those that many apps have. Xcode writes them in files beside the app, and so does
the tool, from what `codesign` tells. For two SDKs the files are the same as those of Xcode 27.1. A maker signs
all of the `.xcframework`, so one that lost the parts for other systems has no valid signature. The tool warns
about it.

## Alternatives Considered

- **`-delay_framework`, an option of the linker.** It puts off what a framework does as it starts, and not its
  loading: the app of the table below took 1,774 ms with it.
- **Static libraries in the executable, started later.** What they need of the system is loaded at the start all
  the same, as StoreKit for Firebase.
- **Mergeable libraries.** They join what is dynamic into the app, for the same start as with static ones. It
  is the other way around.
- **A project of Xcode that the tool writes.** Other tools do that. It builds everything that Xcode can, also
  storyboards and App Intents. It takes seconds in each build, and there are two builds to keep in step.
- **Fetching the SDKs by the Swift Package Manager.** Most makers have a package of it, whose binary parts are
  the same downloads. It would spare the unpacking, and is left for later.
- **Loading as the app starts, on another thread.** The loader has one lock. What the first screen needs of it
  would wait for the SDK.
- **Waiting for the first two seconds also in `load_framework_now`.** Nothing would stand still, and who opened
  the app by a notification of the chat would wait two seconds longer for it.
- **Loading one after the other and starting all of them after the last.** What an SDK does a while after its start
  has the loader for itself then. But the first one waits for all, and nothing of it was seen with these three.
- **Reading the settings that iOS will ask for before loading.** `UIAccessibilityIsSpeakSelectionEnabled` reads
  one of them. The pause went away in 2 of 3 starts, and none of it before the first screen, as there are more.

## Consequences

The same app of one text, without SDKs and with OneSignal 5.9, Intercom 19.14 and Firebase 13.3 (Analytics and
Messaging), built for release. Time from the start of the process to its first frame, on the simulator of iOS
27.0 on an M4, 8 starts of each in turns:

| | Median | From | To |
| --- | ---: | ---: | ---: |
| Without them | 359 ms | 349 | 433 |
| Loaded after the first screen | 355 ms | 348 | 379 |
| Linked to the app | 1,786 ms | 1,741 | 1,852 |

A build in which nothing changed takes 0.5 s, and 0.4 s without them. The framework is in the app only once,
also when an extension uses it.

**The first moments have no SDK.** A crash before Firebase is loaded is not reported, and the app has to keep
what it wants to tell an SDK until then. The crash itself comes to the next start by now (ADR-0171).

**The next screen does not wait for one that is loaded.** Intercom needs PhotosUI, which takes 1.3 s on the
simulator, all of it in the loader: in a loop over all the libraries that are loaded. It was not measured on a
phone. An app with a logo for 0.7 s, and then a field, 40 rows and what comes 0.2 s later, opened without a
console. The medians of 4 starts of each, in turns:

| Intercom is loaded | The screen after the logo | Longest pause until then | And later |
| --- | ---: | ---: | ---: |
| Not at all | 1,198 ms | 35 ms | 6 ms |
| After the first frame, as in version 1.0 | 1,970 ms | 1,526 ms | 8 ms |
| Once the app stands still | 1,130 ms | 28 ms | 15 ms |

What asks the loader for something in that second and a half, as a page that opens, still waits there.

**What cannot wait may hold the screen in the first two seconds.** The same app and SDK, with one part that waits
in `load_framework` to set it up, and one that asks by `load_framework_now`. The medians of 4 starts of each:

| Asked for | The SDK was there after | Longest pause |
| --- | ---: | ---: |
| Behind the logo, 0.9 s after the start | 1,492 ms | 1,442 ms |
| On the first screen, after 1.5 s | 1,663 ms | 1,404 ms |
| At rest, after 4 s | 2,011 ms | 12 ms |

It was set up before it was opened in all 12. The pauses are the reads of settings by iOS, on the simulator.

**One at a time takes a second longer, and the screen waits for no loader.** The same three SDKs, each started as
soon as its part of the app goes on, without a network. 6 starts of each:

| Loaded | Longest pause, median | From | To | The first is started after | And the last |
| --- | ---: | ---: | ---: | ---: | ---: |
| All at once, as in version 1.2 | 1,433 ms | 329 | 2,637 | 4.1 s | 4.2 s |
| One after the other, and then all are started | 270 ms | 261 | 644 | 4.2 s | 4.2 s |
| One at a time, each at rest, as in version 1.3 | 227 ms | 221 | 274 | 2.8 s | 5.3 s |
| The same, with Firebase asked for at once after 3.8 s | 225 ms | 218 | 239 | 2.8 s | 4.7 s |

What is left is OneSignal, which starts for 0.2 s on the main thread.

**No phone and no App Store took such an app yet.** The parts, their signatures and their entitlements were
checked with a signature by nobody and profiles that were made for the test. On the simulator the system started
an extension for notifications and a widget.

Storyboards and App Intents need more tools of Xcode, and are not built. Android has no such thing yet: an
`.aar` with what it needs from a repository.

## Prior Art

- Apple, [Reducing your app's launch
  time](https://developer.apple.com/documentation/xcode/reducing-your-app-s-launch-time): each framework that is
  not of the system adds to the time of a launch, with their number and their size.
- Apple, [Creating distribution-signed code for
  macOS](https://developer.apple.com/documentation/xcode/creating-distribution-signed-code-for-the-mac): code is
  signed from the inside out, each part by itself.
- Apple, [Verifying the origin of your
  XCFrameworks](https://developer.apple.com/documentation/xcode/verifying-the-origin-of-your-xcframeworks): what
  Xcode does with the signature of a maker. It also remembers whose it was, and stops when that changes. The
  tool does not.
- [`Signatures.swift`](https://github.com/swiftlang/swift-build/blob/main/Sources/SWBUtil/Signatures.swift) of
  the build system of Xcode: the format of the files on who signed an SDK, with a word that is misspelt.
- [Dioxus](https://docs.rs/crate/dioxus-cli/0.7.8/source/src/build/apple.rs) compiles a widget from a folder of
  Swift with the compiler alone. The entry point of an extension is from there. Here it may be any extension, in
  Objective-C too, and may use the SDKs of the app.
- [Expo Apple Targets](https://github.com/EvanBacon/expo-apple-targets/blob/main/packages/apple-targets/README.md):
  a folder for each extension, outside of any project, with its `Info.plist` and its entitlements beside the
  sources.
- [Tauri](https://v2.tauri.app/reference/config/) has a list of frameworks to go in the app, for the project of
  Xcode that it writes.
- [React Native](https://reactnative.dev/blog/2024/10/23/the-new-architecture-is-here) loads a native module when
  it is first needed and not as the app starts. That is the code of a module, on the thread that asks. Its
  libraries are linked to the app, and are all loaded before its first line.
- [`requestIdleCallback`](https://developer.mozilla.org/en-US/docs/Web/API/Window/requestIdleCallback) of the web
  calls what can wait in the idle periods of a browser. Its `timeout` is why `settled` has an end.
- [`InteractionManager`](https://reactnative.dev/docs/0.80/interactionmanager) of React Native waits for animations
  and for touches. It does not know of requests, and an app tells it of animations of its own.

## References

- [ADR-0072](adr-0072-packing-for-the-stores-without-their-build-systems.md),
  [ADR-0133](adr-0133-a-session-that-is-played-again.md)
- [Upcoming requirements for SDKs](https://developer.apple.com/support/third-party-SDK-requirements/) of the App
  Store
- `docs/SDKS.md`, `crates/aratu-cli/src/apple/sdks.rs`, `crates/aratu-cli/src/apple/extension.rs`,
  `crates/aratu-system/src/framework.rs`, `crates/aratu-ui/src/settled.rs`
