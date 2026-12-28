# ADR-0129: Files, an owner, a place and a site

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

Four things that many apps ask of a phone were missing: a file of its user, whether its owner holds it,
where it is, and addresses of a site that open the app. ADR-0069 says what a service looks like here.
These four have in common that the phone does not answer as a function does. An answer may take longer
than a frame, come after the app has ended, be wrong at first and right later, or never come. What was
decided about that is here.

## Decision

### A picked file is a copy under its own name

`pick_files(&["pdf", "image/*"])` gives paths in the cache directory. The systems give a right to a file
instead, which ends with the process or the activity, and which only their own functions read. A path is
what `image`, a request and `std::fs` take. Each copy is in a folder of its own, so two files may have the
same name, and it is made on another thread without going through memory. `save_file(path)` is the way
back: the file of the app is written first, and the user says where a copy of it goes.

### The system may end the app while its user chooses

Android ends the process of an app behind the screen of another one if it needs the memory. The result
comes to the next process, where nobody waits for it, and a file that was to be kept is there and empty.
So `startForResult` takes the name of a class that gets the result then, with a text from before
(`LateResult`), and the activity keeps both in its saved state. `save_file` writes its file so.

### The code of the phone counts

`authenticate(reason)` asks for the face, the finger or the code. An app that has a password of its own
to fall back on calls `authenticate_without_code`. The question goes away with the task that asked it.

What the phone asks for, for the words of a switch, is `method()`, and it is known only after a while:
the first answer of `LocalAuthentication` took 10 to 26 ms, of which 2 to 7 load the framework. That is
more than a frame at 120 Hz, so it is asked on another thread, and `Method::Unknown` until then. It is a
word of its own, and not a `None`, which an app would take for a phone that lets anybody in, and open.

A permission is read at once instead, where it is first asked for. A button that asks for what the user
has given would be seen for a frame otherwise. It was so on an iPhone, where an app is not active yet as
it describes its first screen, and the permission was only read once it was.

### How exact a place has to be falls with the time

`find(accuracy)` listens to the system until a position is good enough. Within 20 meters is good at
once, and one that is twice as far off is waited with for a second longer: 80 meters for two seconds, a
kilometer for six. Rough positions begin at 5 kilometers, so nearly all of them are good at once. After
30 seconds without any it is `NotFound`. An old position counts if it is from the last ten seconds, or
from the last ten minutes for a rough one.

If the user lets the app know only the part of the town, nothing exact will come, and nobody waits for
it. An app that needs no more says so, `location = "rough"`, and the systems then offer no more.

`follow(accuracy)` is a signal that lasts as long as the scope that called it. While the app is out of
sight the system is not asked, as it costs battery, and somebody would have to be told.

### The networks around, and then the satellites

A rough place comes from the networks around, which costs little. Android does not say when they know
nothing, as in a phone without the services of Google or far from everything. After two seconds without
a word the satellites are asked too. An app that may only know the part of the town never gets them
from the fused provider, so for it they are asked by themselves.

### Two places are apart as on the earth, and not on a ball

`Place::distance_to` is Vincenty's inverse formula on WGS 84, as on both systems. A ball is off by up to
0.56%, 56 meters in a run of ten kilometers. For places at opposite sides of the earth the formula does
not end, and there the ball answers.

### A site is a link like the others

`links = ["my-app", "https://example.com/boats"]`, and `on_link` gets both. The tool writes the filters of
Android and the entitlement of iOS. What an app cannot do alone is told where it is missing: `aratu links`
writes the two files by which a site agrees, with the key and the identifiers of the app, and
`aratu links --check` asks the site for them as a phone does. On the phone that `aratu run android` uses,
they open the app without the site.

## Alternatives Considered

- **A handle that reads the file of the user where it is**, by `asCopy: false` and `content://`. An app
  could write into it, and it would take no space. It would also be a second way to read a file, for
  every function that takes one, with an end that each app has to call. An app that edits documents
  needs it, and none has asked yet.
- **`method() -> Option<Method>`, which holds the thread for its first answer.** It costs one or two
  frames, as a page of settings opens or the app starts.
- **Asking for it ahead, as each app starts.** An app would pay for it in each run, and use it in few.
- **A secret that only the owner gets**, by an access control of the keychain and a `CryptoObject`. It is
  the only thing that holds against somebody who changes the app. It needs a strong sensor on Android
  and a signed app on a Mac, and what most apps want is a door. It can be added beside `secret`.
- **An element that locks what is in it.** It is thirty lines, in which an app wants its own words. They
  are a sample, `aratu docs diary`.
- **`requestLocation` and `getCurrentLocation`**, which find a place once. The first tells one position,
  once it is as exact as it was asked to be or time is up, "which may take several seconds". Each
  system decides by itself when that is.
- **The library of Google for the place**, `play-services-location`. Its provider is behind
  `LocationManager` since Android 12, on the phones that have it.
- **The place while the app is out of sight.** It needs another permission, a notification on Android and
  a reason for both stores. A run needs it, and it is on the roadmap.

## Consequences

On a MacBook M4, in the simulator of an iPhone 18 Pro with iOS 27 and the emulator of a Pixel 10 with
Android 17, both with a place that was set:

| | iOS | Android |
| --- | ---: | ---: |
| `method()` for the first time, on its thread | 10 to 26 ms | 2.4 ms |
| `location::permission()` for the first time | 1.8 to 4.5 ms | 0.1 to 0.4 ms |
| `find` with a position from just before | 44 to 62 ms | 1 to 7 ms |
| A rough one as the app starts | 0.3 to 0.4 s | |
| A rough one where no network says a word | | 5.8 to 6.5 s |

The last one was not found at all, after 30 seconds, before the satellites were asked.

- **An app grows by what it uses.** For Android, built with `--profile ship`, the `.apk` of a button that
  calls the service has 12 KB more with `biometrics`, 25 KB with files and 37 KB with `location`, of 4.1 MB.
  They were 33, 57 and 61 KB before the crates of the services were compiled for size, as what seldom
  runs. The library of `examples/services`, which has all of them, went from 4,990,408 to 4,784,880 bytes.
- **A picked file takes its space twice**, until the app or the system empties the cache.
- **What is picked while Android ends the app is lost.** Only a file that is being kept gets there: for
  photos, files and the camera nobody has said yet what an app does with them in its next run.
- **An owner is an answer, and no lock.** Somebody who opens the phone with tools reads what the app has
  on the disk.
- **Two questions at once are one**, and the first of them is `Canceled`: both systems show one.
- **The words for the questions of an iPhone come with the crates**, in 24 languages, and are general. A
  reviewer of Apple may ask for the reason of the app, which goes in `[package.metadata.aratu.ios.info]`.
- **The height on an Android before 14 is not from the sea on**, and may be 100 meters off.
- **Links of a site are not tried with an account of Apple.** Their entitlement is in the app for the
  simulator, and a test gives the app an address as the system does.
- **Nobody has walked with it.** The simulator goes along a street and the emulator jumps, and both are
  followed to the meter.

## Prior Art

- [Access documents and other files from shared storage](https://developer.android.com/training/data-storage/shared/documents-files)
  and [UIDocumentPickerViewController](https://developer.apple.com/documentation/uikit/uidocumentpickerviewcontroller):
  no permission is needed where the user takes part, and Apple's picker can make the copy. It advises
  against a copy that can be avoided, and here it cannot.
- [Logging a User into Your App with Face ID or Touch ID](https://developer.apple.com/documentation/localauthentication/logging-a-user-into-your-app-with-face-id-or-touch-id)
  and [Show a biometric authentication dialog](https://developer.android.com/identity/sign-in/biometric-auth):
  the code of the phone as the way out when a face or a finger is not known, in one dialog.
- T. Vincenty,
  [Direct and Inverse Solutions of Geodesics on the Ellipsoid with Application of Nested Equations](https://www.ngs.noaa.gov/PUBS_LIB/inverse.pdf):
  the formula for the distance.
- [Request location permissions](https://developer.android.com/develop/sensors-and-location/location/permissions):
  a user may give only the approximate place, whatever the app asks for, and the app has to work with it.
- [requestLocation()](https://developer.apple.com/documentation/corelocation/cllocationmanager/requestlocation()):
  the alternative for a place that is asked for once.
- [Creating a Statement List](https://developers.google.com/digital-asset-links/v1/create-statement) and
  [Supporting associated domains](https://developer.apple.com/documentation/xcode/supporting-associated-domains):
  the two files of a site, and how they have to be sent, which is what `--check` looks at.

## References

- [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md),
  [ADR-0117](adr-0117-an-app-inside-of-any-activity.md), [ADR-0121](adr-0121-a-test-does-what-a-person-can.md)
- `crates/aratu-system/src/files.rs`, `crates/aratu-android/java/dev/aratu/LateResult.java`,
  `crates/aratu-biometrics/`, `crates/aratu-location/src/search.rs`, `crates/aratu-location/src/place.rs`,
  `crates/aratu-cli/src/web_links.rs`, `crates/aratu-cli/src/rough_location.rs`
- `crates/aratu-android/tests/apps/`: `FilesTest`, `OwnerTest`, `PlaceTest` and `LinksTest`;
  `crates/aratu-metal/tests/`: `files.m`, `owner.m`, `place.m` and `links.m`
