# ADR-0165: Tasks That Begin Again

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

An app asks another one for something and waits: the camera for a photo, the picker of the phone for a file, the
browser for a page to sign in. It is out of sight meanwhile, and the camera needs much memory, so Android may end its
process then. The user comes back to a new one. The screens are there again, as `saved` and `Stack::saved` keep them,
but the future that waited is gone, and with it the photo that was taken. It happens on phones with little memory, and
hardly ever on the one of a developer.

Only `save_file` was right, as the system gave the result to a class that writes the file (ADR-0129). The app did not
hear of it. What a future was about to do with a photo is its own code, and no class can do it.

## Decision

**A `resumable` is a task with a name.** The app describes it where the screen is, `start` begins it, and `is_running`
is for a spinner. It is noted in the saved state while it runs. If the system ends the app then, the task begins again
as soon as the next process describes it. In an app that its user closed it does not, as nothing is restored there.

```rust
let send = resumable("send", move || async move {
    let Some(photo) = open_camera().await else { return };
    let address = step(|| upload(photo)).await;
    message.set(address);
});
```

**What other apps gave is kept until the task is done.** The task runs from its start again, and what it asks for is
there at once: the user is not asked for a second photo. This is so for `open_camera`, `pick_photos`, `pick_files`,
`pick_contacts`, `save_file`, `sign_in` and `Appointment::add`.

**A `step` keeps what comes of a part of the task**, so that a photo is not sent twice. What a step gives is written
as JSON into the saved state, so it is a path or a number and not the photo. Steps are known by their order. One that
has steps of its own names them after itself, so that they do not count for the task.

**On Android the answer waits for the task.** The activity keeps the name of the step with the request, in its saved
state. If the answer comes to another process, it waits there until the step asks again, by the same name. If the
other app is still open, the step waits for it and does not open it a second time. A link that ends a sign-in waits
too, for browsers that open it and do not return it as a result.

On an iPhone the pickers and the page to sign in are over the app, which is in sight then. If it is ended all the
same, they open again with the task.

## Alternatives Considered

- **A callback for each kind of result, registered as the app starts**, as `registerForActivityResult` wants it. What
  comes after the answer is then no longer the rest of the function that asked, and has to find out what it was for.
- **A function that returns what was lost**, as image pickers for React Native and Flutter have. An app has to know of
  it, to call it as it starts, and to guess what the photo was for.
- **The future itself in the saved state.** Rust cannot write one down.
- **Names for steps.** Each would have to be told apart by hand. The order does it as long as a task asks for the same
  things in the same order, which one that runs from its start does.
- **Every `spawn` begins again.** Most tasks are for the screen as it is now, and one that sends a message must not do
  it twice unasked.

## Consequences

### Positive

- A photo, a file and a sign-in reach the app whatever Android does meanwhile, with code that reads as before.
- It is tried without a phone: `app.restart(run)` ends the app as the system does, in the middle of a task.

### Negative

- What is outside of steps is done again. A task that must not do something twice puts it into a step.
- Android takes about 1 MB of saved state for all of an app, so steps are for small things.
- A task that `spawn` begins is still gone with the process.

## Prior Art

- [Getting a result from an activity](https://developer.android.com/training/basics/intents/result), of Android, which
  tells why the callback is registered apart from the request.
- [`getPendingResultAsync`](https://docs.expo.dev/versions/latest/sdk/imagepicker/) of Expo and `retrieveLostData` of
  [`image_picker`](https://pub.dev/packages/image_picker) for Flutter: the photo that the process before asked for.
- [Workflows](https://developers.cloudflare.com/workflows/build/rules-of-workflows/) of Cloudflare, for tasks of a
  server that go on after a failure: each has steps, and what a step gave is kept.

## References

- [ADR-0129](adr-0129-files-an-owner-a-place-and-a-site.md),
  [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md)
- `crates/aratu-ui/src/resumable.rs`, `crates/aratu-android/java/dev/aratu/ActivityRequests.java`,
  `crates/aratu-android/tests/apps/MeanwhileTest.java`, `examples/services/src/camera.rs`
