# ADR-0153: Work That Nobody Sees

**Status:** Accepted
**Date:** 2026-12-29, amended 2026-12-30
**Version:** 1.2

---

## Context

A server has something for an app and not for its user: a chat was read on another phone, or a price changed. The app
keeps it, and may tell the user in its own words. Other apps look every few hours for what is new, so that it is there
before somebody opens them. The app is closed at both times. The system starts its process, gives it half a minute,
and shows nothing of it.

An app of Aratu was its screens. Futures, timers and what comes from other threads went on with the frames of a
window, and without one none of it ran. A message without a title was lost once the system had ended the app
(ADR-0152).

The systems call a class for this, by its name in the manifest of an Android app, or by what an iPhone was told while
the app launched.

## Decision

### The work is said in `run`, before the app opens

```rust
pub fn run() -> Result<(), Error> {
    on_refresh(look_for_messages);
    aratu::run(Config::default(), app)
}
```

The process that the system starts calls the `run` of the app, as it does when somebody opens it, and stops where
`aratu::run` would open the screen. Then it does what `on_refresh` was given. There is no second beginning of the app
to keep the same as the first, and no name to write in three places.

### One function for the time and for the server

It gets a `Wake`, whose `data` is what the server said, and empty when the time had come. What an app does is mostly
the same: it asks its server what is new.

### Futures go on without frames

`aratu-ui` runs them on a thread that has no app, with the same timers and the same threads for `background`. Neither
the renderer nor the fonts are touched. On an iPhone it is the main queue, as the system may open the app in the
middle of it, and the screen then goes on with the same futures.

### What is kept is written at once

What is `persisted` waits for 0.2 s, so that many changes are written once. The process may end with the work, so
there it does not wait (version 1.1): before, a change in the last 0.2 s was lost.

### An open app does it itself

The app may be open behind another one. Its own thread does the work then, with the database that it has open and the
signals that it shows, and no second thread writes to the same places. A job keeps the process of an Android app awake
meanwhile.

An app that opens in the middle of the work is on another thread than that. What is `persisted` is one file with all
the values, and each thread had them as they were when it began: the one that wrote last took back what the other had
changed. Now both have the same ones (version 1.2), and a signal of the app still shows what it had until the app is
opened again.

### In sight it is a message, and out of sight it is work

`on_message` hears of a message without a title while the user has the app before them. Behind another app or closed,
it goes to `on_refresh`. So the function that tells the user of something is there for each time at which they would
not see it in the app.

### The first time is later, and opening the app does not put it off

`refresh_every(six_hours)` is called as the app opens. A periodic job of Android may run at once, which is while the
user looks at the app, so it gets a window of three hours at the end of each period. What waits already with the same
interval stays as it is on both systems. The system is asked on another thread: it took 0.5 to 1.7 ms of the first
frame in the emulator.

### Commands that wake the app

`aratu refresh` runs the job of an Android app by `cmd jobscheduler run`. A simulator has no `BGTaskScheduler`, but it
still calls the method that iPhones had before that one, and in a simulator Aratu listens to it. By that way `simctl
push` tells an app of a message without a title, and leaves out what is in it. So `aratu push` puts that in a file,
which the app takes, and says so if it did not.

## Alternatives Considered

- **A function that the system calls beside `run`**, named in `Cargo.toml`, marked in the code as in Flutter, or
  registered by a name as in React Native. It begins without what the app sets up in `run`, and each of these projects
  explains in its documentation where such a function may stand.
- **`WorkManager` on Android.** It is built on `JobScheduler`, which has all of this by itself, and it brings a
  database of its own.
- **All of it within `onMessageReceived`.** Firebase gives that some seconds, and says to schedule a job for more.
- **The screens of the app without a window**, so that an app needs no second function. It would build for nobody what
  it has to throw away, and each effect of a screen would run at a time that its author did not think of.
- **`on_message` for all of it.** An app that is closed has no screen that could have called it.
- **`BGProcessingTask`**, for minutes while the phone is charged. Nothing in Aratu needs it yet, as files come and go
  without the app (ADR-0144).

## Consequences

### Positive

- A closed app begins to work 33 to 47 ms after its process was made, with 12 MB of memory (PSS) against 20 MB with
  its screen: `examples/push` built for release, in the emulator with Android 17, five times, 2026-12-29.
- `fetch`, SQLite, secrets and `background` work in it, on both systems: tried on the same day with an app that was
  closed and one that was behind another, woken by a message and by the time.
- What wakes the app is tested with the SDK of Firebase and the scheduler of Android, in sight, behind another app and
  closed, and in a simulator with the app open and closed (`crates/aratu-push/test.sh`). In a test, `wake(&mut app,
  run, [])` does it without a phone.
- An app without the feature has none of it.

### Negative

- **Not tried on a phone.** `BGTaskScheduler` is not in a simulator, and a message of APNs needs an account of Apple.
- **The system decides, and may never do it.** An iPhone does not start an app that its user closed in the list of
  open apps until they open it again.
- **25 seconds.** What takes longer is given up, before the system would end the process.
- **What needs a screen does nothing**: the camera, a share sheet, the code of the user.
- An app inside another one, on iOS, is not woken: the delegate is that of the app around.

## Prior Art

- Apple,
  [`application(_:didReceiveRemoteNotification:fetchCompletionHandler:)`](https://developer.apple.com/documentation/uikit/uiapplicationdelegate/application(_:didreceiveremotenotification:fetchcompletionhandler:)):
  the app is launched for it, has 30 seconds, and is not launched after its user has closed it.
- Apple, [`submit(_:)`](https://developer.apple.com/documentation/backgroundtasks/bgtaskscheduler/submit(_:)): another
  request takes the place of the one that waits, and an app has one task to refresh.
- Apple, [Starting and Terminating Tasks During
  Development](https://developer.apple.com/documentation/backgroundtasks/starting-and-terminating-tasks-during-development):
  how a task is started by hand on an iPhone, and only there.
- Android, [`JobInfo.Builder`](https://developer.android.com/reference/android/app/job/JobInfo.Builder) and
  [`JobScheduler`](https://developer.android.com/reference/android/app/job/JobScheduler): the window at the end of a
  period, jobs that run as soon as possible, and `enqueue`, by which one message after another waits for its turn.
- Firebase, [Receive messages](https://firebase.google.com/docs/cloud-messaging/android/receive-messages): what gets
  to an app that is away, and that longer work belongs into a job.
- React Native, [Headless JS](https://reactnative.dev/docs/headless-js-android): a task with a name, on Android. By
  default it is an error while the app is in the foreground.
- Expo, [BackgroundTask](https://docs.expo.dev/versions/latest/sdk/background-task/) and
  [TaskManager](https://docs.expo.dev/versions/latest/sdk/task-manager/): no component is mounted, so the task is
  defined outside of them. It is not there in a simulator, and has a function to try it.
- [Firebase for Flutter](https://firebase.google.com/docs/cloud-messaging/flutter/receive-messages): a marked function
  at the top level, on Android in an isolate that has no state of the app.
- Capacitor, [Background Runner](https://capacitorjs.com/docs/apis/background-runner): a JavaScript environment of its
  own for each event.

## References

- [ADR-0144](adr-0144-files-that-come-and-go-while-the-app-is-away.md),
  [ADR-0152](adr-0152-what-a-server-tells-an-app.md)
- `crates/aratu-refresh`, `crates/aratu-ui/src/unseen.rs`, `crates/aratu-push`, `examples/push`
