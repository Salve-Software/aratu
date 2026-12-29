# ADR-0151: SDKs of Others on Android, Without Gradle

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.0

---

## Context

Push notifications, purchases, maps and reports of crashes come from companies, as libraries of Java. Such an SDK is
an `.aar`: compiled classes, resources, native libraries, a manifest, and rules for the tool that shrinks code. It
seldom comes alone. Firebase Messaging 26.0 is 62 files, and with OneSignal 5.11 there are 96. A maker tells a
repository what each one needs, for Gradle to find.

`aratu build android` packs an app without Gradle (ADR-0072), and no `.aar` could go in. An app with an SDK had to be
built as a library, for an app of Gradle around it.

## Decision

### The app names them, and the tool does the rest

`sdks` under `[package.metadata.aratu.android]` is a list of what a maker writes in `implementation("…")`, or of files.
Those of a dependency are joined to those of the app, as with iPhones (ADR-0142), so a crate that wraps an SDK brings
it.

### Versions are chosen by the rules of Gradle

Makers try their SDK with Gradle, so another rule would give versions that nobody has tried. Of each library the latest
version that anything asks for is taken. What only a version that lost had asked for does not count, so the graph is
walked again until nothing changes. The tool reads the metadata that Gradle publishes, which may have one file for a
phone and another one for a server, and the POM of Maven where there is none.

One thing is known to the tool itself. Kotlin 1.8 took two libraries into a third one, and until 1.9.20 only the plugin
of Kotlin for Gradle knew that the old ones would bring the same code twice.

### What was found is kept in `aratu.lock`

It has each file with its sum, in the order in which they count: who needs another one comes before it. It is for the
repository of the app, as a `Cargo.lock` is. The files themselves are kept once for all apps.

### The manifests become one

What the app says counts more than what an SDK says, and an SDK more than what it needs. The markers by which a manifest
speaks to the merger of Google are understood. An app does not write them: `without` is a list of names that it does not
want, wherever they are.

### An SDK finds its resources by the numbers of the app

Its classes ask a class `R` that is not in the file, as the numbers are only known once all resources are linked. The
linker tells them, and the tool writes that class for each SDK. Of texts only the languages of the app are kept, if it
says which it has.

### In development code is converted, and in a release it is shrunk

R8 leaves out what nobody calls, and gives short names to the rest. It is in the same archive as the converter of the
build tools, so nobody installs anything. What the manifest and the resources name is kept by rules that the linker
writes, and what the system finds by its name by those that each app of Android Studio has. The Java of Aratu and of the
app stays as it is, for Rust finds it by its names. The table of the names goes beside the symbols of the app, and in
the bundle for Google Play.

R8 looks at all the code at once and takes most of the time of a build. In development the code of the SDKs is converted
once and kept.

### `google-services.json` is read by the tool

The plugin of Google for Gradle makes texts of it, and its documentation tells which. Without them Firebase has to be
started by the app, and is not there when a message starts the process.

### An app calls an SDK by a class of its own

`java` has been the way for the Java of a crate since the first one. An app has its own there too, compiled against the
SDKs, and `aratu::android` has the few functions of the framework by which Rust calls it on the right thread and gets an
answer. A binding of each class of an SDK to Rust would be longer than the ten lines of Java that an app needs.

## Alternatives Considered

- **A project of Gradle that the tool writes.** Dioxus and Tauri do that. It builds all that Gradle can, with its
  plugins. It is a second build beside that of cargo, with a JVM that stays in memory, versions of its own to keep in
  step, and files in the app that somebody has to understand when it fails.
- **To run Gradle only to find the versions.** The answer is the right one by definition. It asks for an installation
  of Gradle, and for 100 MB of it. It is how the tool was checked instead.
- **PubGrub**, the algorithm of `mvn` of xbuild. It finds versions that all agree to, or says why there are none. Makers
  rely on it that the latest one wins, also over somebody who asked for an older one.
- **The nearest version wins**, as Maven does. The metadata is for Maven too, and the makers of Android do not try it.
- **To shrink in development too.** Each change of the app would wait for it.

## Consequences

### Positive

- With 13 sets of SDKs, 2026-12-28, the files are those that Gradle 9.4.1 finds for the same list: OneSignal, Play
  Billing, Intercom, Sentry, RevenueCat, Google Maps, Facebook, Stripe, AppsFlyer, Google Ads, Mixpanel, Datadog, and
  four parts of Firebase by their list of versions. The sets have 20 to 172 files. Two jars without a class and an empty
  `.aar` make the only differences.
- The manifests of these apps are those of the merger of Google (`manifest-merger` 32.5.3), element by element. That of
  Intercom lacks one permission, to read files, which the system gives by itself with the one to write them.
- An app with Firebase Messaging and OneSignal, 96 files, has 5.6 MB in place of 4.1. It was opened on the emulator
  (Android 17) as a release, in development, and as `bundletool` makes it of the bundle for Google Play. In each both
  answered to Rust.
- With `languages = ["en", "pt-BR"]` the table of its resources has 381 KB in place of 636.
- In development a second build packs that app in 2.1 s, and one with other Java in 6.7 s, on an Apple M4.

### Negative

- **What a plugin of Gradle does for an SDK is not done**, but for the one of Google. Crashlytics needs a file that the
  command line of Firebase writes. The SDK of Sentry works, and its plugin does not watch the calls of the app.
- **Kotlin is not compiled.** An SDK may be written in it, and the class of the app that calls it is in Java. What only
  Kotlin can call, such as a function that suspends, needs a library around it.
- **An SDK for phones with Android 12 or later is refused**, as Aratu runs on Android 11.
- A release takes longer: R8 reads all the code of the SDKs, also that of which nothing is left.
- What an SDK starts by itself runs before the first screen.
- Resources that nobody uses stay in the app.

## Prior Art

- Gradle, [Graph Resolution](https://docs.gradle.org/current/userguide/graph_resolution.html): of all versions that are
  asked for the highest is taken, and [the metadata that it
  publishes](https://github.com/gradle/gradle/blob/master/platforms/documentation/docs/src/docs/design/gradle-module-metadata-latest-specification.md).
- Maven, [Introduction to the Dependency
  Mechanism](https://maven.apache.org/guides/introduction/introduction-to-dependency-mechanism.html): the nearest
  definition wins, which is an alternative above.
- Android, [Manage manifest files](https://developer.android.com/build/manage-manifests): what counts more in the one
  that is made of many, and the markers for it.
- Android, [the parts of an
  AAR](https://developer.android.com/studio/projects/android-library#aar-contents), and [where a jar has its
  rules](https://developer.android.com/topic/performance/app-optimization/library-optimization).
- Google, [the plugin for
  `google-services.json`](https://developers.google.com/android/guides/google-services-plugin): each text, and where it is
  in the file. It also says that an app may write them itself.
- Kotlin, [Versions alignment of transitive
  dependencies](https://kotlinlang.org/docs/gradle-configure-project.html#versions-alignment-of-transitive-dependencies):
  who knows since when that two libraries went into a third one.
- [`mvn` of xbuild](https://github.com/rust-mobile/xbuild/tree/master/mvn), a resolver of Maven in Rust for apps without
  Gradle. It reads POMs and finds versions with PubGrub. Here the rule and the metadata are those of Gradle.
- [Dioxus](https://docs.rs/crate/dioxus-cli/0.7.8/source/src/build/android.rs) and
  [Tauri](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-cli/templates/mobile/android/app/build.gradle.kts)
  write a project of Gradle, to which an app adds what it needs.

## References

- [ADR-0072](adr-0072-packing-for-the-stores-without-their-build-systems.md),
  [ADR-0117](adr-0117-an-app-inside-of-any-activity.md),
  [ADR-0142](adr-0142-sdks-of-others-loaded-after-the-first-screen.md)
- Android, [AAPT2](https://developer.android.com/tools/aapt2): `--output-text-symbols`, `--proguard` and `-c`
- `docs/SDKS_ANDROID.md`, `crates/aratu-cli/src/android/sdks.rs`, `crates/aratu-cli/src/android/code.rs`
