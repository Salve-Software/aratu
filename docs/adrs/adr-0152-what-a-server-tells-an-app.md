# ADR-0152: What a Server Tells an App

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.1

---

## Context

A message in a chat, a parcel that is there, a payment: an app is told of it by its server, and most of the time it is
closed then. Aratu had notifications that the app itself shows (ADR-0132). For those of a server an app needed an SDK of
some company, with Swift and Java around it.

An iPhone gets them through APNs, and an Android phone through Firebase. Each has an address of its own for an app on a
phone, functions of its own to hear of it, and its own place for what the server puts beside the words. An app of React
Native or Flutter has three functions for a tap: one if the app was closed, one if it was away, one if it was open.

## Decision

### A crate that brings what each phone needs

`aratu-push` has the SDK of Firebase in its `Cargo.toml`, as an app would (ADR-0151), its service in Java, and the
entitlement for iPhones. An app turns the feature `push` on. It adds `google-services.json`, which only its maker has.

### An address, and who it is for

`token()` is a signal: an effect sends it to the server, and again when it is another one. There is no function that asks
for it and no other that hears of a change. It says who takes the message, `apple`, `apple-sandbox` or `firebase`, as a
server has to know that and mostly guesses. An app signed for development is known only to the APNs for development, and
its profile tells so.

Firebase gives an installation ID. Its registration tokens are deprecated since June 2026.

Nothing is asked, of Apple or of Google, before the app reads `token()`. The SDK of Firebase would do it at the first
start.

### A tap is a link

What was tapped comes to `on_link`, as from a web page or from a notification of the app itself: `link`, in the same place
for both systems. It is the same whether the app was open, away or closed, and there is one place in the app that opens a
screen for an address.

### Whoever is on the screen says whether the user is told

A notification that comes while the app is open is shown, as it is when it is closed. `on_message` hears of it and can say
no. It ends with the scope that called it, so the screen of a chat keeps its own messages quiet, and only while it is
open.

### The delegate of an iPhone gets its methods from the crate

UIKit tells the token to the delegate of the app, which is a class of `aratu-metal`. Apple writes to the maker of each app
whose delegate has these methods and whose signature lacks the right to push. So the crate adds them as the app starts.

### A command stands for the server

`aratu push "Ana" --link app://chats/7` gives the app what its server would send. On a simulator that is `simctl push`. On
Android only Google Play services may hand a message to an app, and the app itself. The shell of a phone can act in the
name of an app in development, so the message goes through the SDK as a real one does.

## Alternatives Considered

- **The SDK of Firebase on iPhones too**, so that a server sends to one address. It is several frameworks that load as the
  app starts, and the messages go through APNs all the same. Two addresses with their names beside them cost a server one
  `match`.
- **A service of our own between the server and the phones**, as Expo has. Somebody has to run it.
- **`UnifiedPush`**, for phones without Google. The user has to install another app for it. It can become one more
  `Service`.
- **`on_tap`, for notifications.** Then an app has two ways to open a screen from outside, and has to look for the first
  tap as it starts.
- **A message is not shown while the app is open**, as in Flutter. Most apps then write the code that shows it.
- **Registration tokens of Firebase**, which each older library for servers knows. Those take the new ones in the same
  field.

## Consequences

### Positive

- The same on both phones: open, away, and started by the tap. On Android it is tested in all three, with messages that go
  through the receiver of the SDK, and on an iPhone while the app is open, by `simctl push`, 2026-12-29.
- A simulator gets a token of APNs in a second, with no account.
- The SDK of Firebase, 62 files, adds 0.44 MB to a release for Android. An app without the feature has nothing of it.

### Negative

- **Not tried with a server.** No message has come through APNs or Firebase itself: that needs their accounts.
- **What is only for the app gets lost once the system has ended it**, unless the app has the feature `refresh`
  (ADR-0153).
- **No picture in a notification on an iPhone.** That is an extension in Swift (ADR-0142). Firebase shows one by itself,
  but not while the app is open.
- **No token without Google Play services.**
- An app inside another one, on iOS, gets none: the delegate is that of the app around.

## Prior Art

- Apple, [Registering your app with APNs](https://developer.apple.com/documentation/usernotifications/registering-your-app-with-apns):
  to register at each start, and to keep no token on the phone.
- Apple, [`identifier`](https://developer.apple.com/documentation/usernotifications/unnotificationrequest/identifier): a
  notification from a server has the `apns-collapse-id` as its name.
- Firebase, [from tokens to installation IDs](https://firebase.google.com/docs/cloud-messaging/migrate/tokens-to-fids), and
  [what a message does while an app is away](https://firebase.google.com/docs/cloud-messaging/android/receive-messages): the
  data is in the extras of the first activity.
- [`expo-notifications`](https://docs.expo.dev/versions/latest/sdk/notifications/): one that comes while the app is open is
  shown, unless a handler says no. There the handler is one for the whole app.
- [Firebase for Flutter](https://firebase.google.com/docs/cloud-messaging/flutter/receive-messages), and
  [Capacitor](https://capacitorjs.com/docs/apis/push-notifications): the other names of all this.
- [UnifiedPush](https://unifiedpush.org/developers/intro/).

## References

- [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md),
  [ADR-0132](adr-0132-the-clock-of-the-user.md),
  [ADR-0151](adr-0151-sdks-of-others-on-android-without-gradle.md),
  [ADR-0153](adr-0153-work-that-nobody-sees.md)
- `docs/PUSH_SERVER.md`, `crates/aratu-push`, `examples/push`
