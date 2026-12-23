# ADR-0072: Packing for the stores without their build systems

**Status:** Accepted
**Date:** 2026-12-23
**Version:** 1.0

---

## Context

An app of Aratu is a library of Rust, a manifest, an icon and the Java or the entries of
`Info.plist` that its crates bring (ADR-0069). Google Play takes an App Bundle (`.aab`), which
Gradle makes, and App Store Connect takes an `.ipa`, which Xcode exports from a project. Both would
bring a second build system, with its files in each app, minutes of a first build and versions to
keep.

A build for release has no symbols: they are 17.5 MB for `examples/mail`, and the library has 2.9.
Without them the report of a crash has only addresses.

## Decision

**The tool packs both, with the programs of the SDKs.** `aratu build android --store` links the
manifest and the resources with `aapt2 --proto-format`, and writes the rest of the [format of a
bundle](https://developer.android.com/guide/app-bundle/app-bundle-format): the code, the libraries
and two short messages of Protocol Buffers. `aratu build ios --store` builds for phones, adds to
`Info.plist` the versions of Xcode that App Store Connect asks for, signs with `codesign` and packs
the `.ipa`.

**Signing is told by variables of the environment**, which a CI keeps as secrets:
`ARATU_KEYSTORE` and `ARATU_KEYSTORE_PASSWORD`, or `ARATU_SIGNING_IDENTITY` and
`ARATU_PROVISIONING_PROFILE`. Without them the result is unsigned, with a warning. The entitlements
are those of the profile, made exact for the identifier of the app.

**Symbols are always made, and kept beside the app.** Every release is built with the tables of
lines. On Android the tool copies them to `<app>.symbols` and strips the library itself, and on
Apple systems it keeps the `dSYM`. The bundle also has them, for the reports of Google Play.

**`aratu symbolicate` reads the reports itself**, with `addr2line`: tombstones and logcat, and the
`.ips` files of Apple. It finds the symbols by the build that the report names, and tells inlined
functions too.

**An app is given only what it depends on.** The dependencies come from `cargo tree` for its
package. The metadata of a workspace joins the features that all of its apps ask for, and the
example of mail asked for the camera.

## Alternatives Considered

- **Gradle, with a template project.** What everyone knows, and what plugins of others need. The
  first build takes minutes, and the app would have two manifests to keep in step.
- **`bundletool build-bundle`.** It writes those two messages, and is a download of 31 MB that
  needs its own updates.
- **`llvm-symbolizer` and `atos`.** Each reads one platform, on a computer that has its SDK.
- **Symbols only when asked for.** Whoever needs them has already published the build.

## Consequences

`bundletool` 1.18.3 takes the bundle of `examples/mail` as valid, and installed the app from it in
two parts on the Android 17 emulator. A crash of an app built for release told the function and the
line, 12 functions deep, with those inlined between them.

The library has the same size as before, and the build takes the same time: 44 s for `examples/mail`
on an M4, with every crate.

**No `.ipa` was signed yet**, so no phone and no App Store Connect took one. Uploading is left to
Transporter or `xcrun altool`.

Only `arm64-v8a` is in the bundle: Chromebooks with Intel processors do not get the app. There are
no feature modules and no asset packs.

## References

- [ADR-0067](adr-0067-reloading-the-app-as-a-dynamic-library.md),
  [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md)
- `crates/aratu-cli/src/android/`, `crates/aratu-cli/src/apple/`, `crates/aratu-cli/src/symbols.rs`
