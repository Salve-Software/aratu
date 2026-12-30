# ADR-0069: Services of the system in crates of their own

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.4

---

## Context

An app needs the camera, notifications, photos, links and a clipboard, and an app that does not need
one of them should not pay for it: in size, in permissions, in entries of its manifest, or in the
review of a store, which asks about every API in the binary.

## Decision

**What costs nothing is in `aratu-system`**: links, sharing, the clipboard, photos through the
picker of the system, directories and values kept on the disk. A service with a permission, a
dependency or a change to the manifest is a crate, and a feature of `aratu` with the same name.

**A crate brings its part of the application.** `[package.metadata.aratu.android]` names its folders
of Java and resources and a file with elements for `<application>`, and `ios` the entries of
`Info.plist`. `cargo aratu build` merges them, the dependencies first and the app last, so that the
app wins.

**Java calls closures of Rust.** `aratu_android::callback` returns a `java.util.function.Consumer`
that owns one, and `AratuDelegate` has `startForResult` and `requestPermissions` with a consumer for
the answer. A service needs no `native` method and no identifiers of its own.

**An answer is a future.** The platform's side gets a `ReplySender`, usable from any thread, and the
app awaits it.

**A permission has one form.** `Permission` is `Undecided`, `Granted` or `Denied`, where denied
means that the system will not ask again. `permission()` of each crate is reactive and is read again
when the app comes back to the front, for instance from the page that `open_settings` shows. Android
does not tell a permission that was never asked for from one that cannot be asked for again, so the
activity remembers the first refusal.

**Secrets are in the keychain, behind a signal.** `secret(key)` is a `Signal<Option<String>>`, and
setting it to `None` deletes it. iOS keeps a keychain after the app is uninstalled, so the first run
of an installation deletes what the last one left. On Android the values are ciphered with a key of
the system's keystore and kept in a file. A secret stays on its phone, since version 1.3 on an iPhone too:
a backup does not bring it to another one, where its user signs in again.

**What the phone refuses is told to the app**, since version 1.4. The keychain may not answer before the phone was
unlocked once, a disk may be full, and the key of an Android phone may no longer fit. The signal has the new value
then, so the app looks right until it opens again without it. `on_storage_error` calls a function of the app with
the key and the reason, for `secret` and for `persisted`, whether it was to be written, deleted or read. A line for
the console alone is read by nobody on the phone of a user.

- It is one function for all values, as an app does the same for each of them. In `run` it hears also of the work
  that is done while nobody sees the app. What went wrong before there is one waits for it.
- It is told once for each value, until that works again. Without it, a full disk would call it with each change.
- No part of the value is in it. The error of `serde` has one at times, so it stays on the console.
- What was refused is tried again with the next change and as the app is left, as most of these causes go away.
- A secret that cannot be read is `None`, and an app that takes this for a user who signed out should not delete it.
  Where a backup brought the file of another Android phone there is no key, and so no secret and no error.

**Signing in is done by the browser of the system.** `sign_in(url, scheme)` shows the page in
`ASWebAuthenticationSession` or in Chrome's Auth Tab, with the cookies of the user's browser, and
answers with the link that the page goes to. On an Android without Auth Tab it opens a common tab,
and the activity takes the link by its scheme.

**In a headless app nothing leaves the test.** The directories are temporary, `opened`, `shared` and
`copied` tell what the app asked for (version 1.2, ADR-0121), and a test decides with
`answer_requests_with`, `open_urls_with` and `pick_photos_with` how the user answers.

## Alternatives Considered

- **One crate with everything.** The linker drops unused code, but not Java, permissions or manifest
  entries, and iOS ends an app that uses the camera without a text that says why.
- **Traits that an app implements in Swift or Kotlin.** It moves the work to whoever writes the app.
- **Signing in inside a web view.** Google refuses it, and the app could read the password.
- **Asking for permissions at launch.** Both systems advise against it, and users refuse more.
- **An answer for each secret, as `keep(key, value).await`.** It would be asked for where a secret is set, and not in
  the other places, nor for one that is read.
- **The error beside the value**, as `Live::error` of a database. Each value would have to be watched for it.

## Consequences

`examples/services` uses all of them. On the Android 17 emulator the camera was refused twice,
allowed in the settings and shown as such on the way back. On the iOS simulator the states were
read, and haptics, the camera and the settings were not tried on a phone.

Signing in was done from end to end on both, as was a secret across a restart and an installation.

An app that took the right to write from its own folder was told of it on the simulator of iOS 27.0 and on the
emulator of Android 17, and had its value after the next start, as it was left in between. On Android it was also
told of a secret whose text was spoiled, with the reason of the key store. No keychain that refuses was tried.

Each crate has code for four platforms, and Linux and Windows get only links, directories and stubs.

Reading the state of notifications blocks the first caller on iOS, for up to 0.1 s if the system
does not answer.

## Prior Art

- [Manage manifest files](https://developer.android.com/build/manage-manifests): the manifests of
  libraries merged into that of the app, by priority.
- [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252), OAuth 2.0 for Native Apps: signing in belongs
  in the browser of the system, and not in a view of the app.
- [MMKV](https://github.com/Tencent/MMKV/wiki/android_advance), a store of small values for phones: one handler for
  the app, given as it starts, hears of a file that is damaged. It decides whether to recover what is there.
- [`SecureStore`](https://docs.expo.dev/versions/latest/sdk/securestore/) of Expo rejects the promise of a value that
  cannot be stored or read, where each call has to deal with it.
- [`KeyStoreException`](https://developer.android.com/reference/android/security/KeyStoreException) of Android tells
  whether the same is likely to work at a later time, which is why a refused secret is tried again.
- Apple, [`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`](https://developer.apple.com/documentation/security/ksecattraccessibleafterfirstunlockthisdeviceonly):
  for what is needed while the app is out of sight, and does not go to another phone.

## References

- [ADR-0061](adr-0061-futures-on-the-uis-thread.md),
  [ADR-0066](adr-0066-native-views-between-the-layers.md)
- `crates/aratu-system/`, with `src/storage_error.rs`, `crates/aratu-notifications/`, `crates/aratu-camera/`,
  `crates/aratu-auth/`, `crates/aratu-android/src/activity.rs`,
  `crates/aratu-android/src/permissions.rs`
