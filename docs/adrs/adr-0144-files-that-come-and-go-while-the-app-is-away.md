# ADR-0144: Files That Come and Go While the App Is Away

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.0

---

## Context

A film for a flight, or the photos of a visit where there was no signal. `fetch` ends with the app: an iPhone
stops it some seconds after another app is opened, and Android ends the process when it needs the memory. The
user comes back to a film that has to begin again, or thinks that the photos were sent.

Both systems have a way for it, and the two have little in common. On an iPhone a process of the system carries
what an app hands over, in a background `URLSession`, and wakes the app at the end. Android carries nothing. It has
jobs, for which it keeps the process of an app or starts it again.

## Decision

### A transfer has a name, and the app is told of it by signals

`download(request, file)` is the transfer that brings a file to its place, and `upload(name, request)` the one that
sends a request with its files. The same place or name gives the same transfer, wherever it is asked for, so the row
of a list and the page of a film say the same with nothing between them. `state`, `progress` and `bytes` are read
like any signal. `transfers()` are those that were started, also before the app was opened.

Nothing begins by itself. What was under way as the app ended goes on when the app is opened again and asks for a
transfer, if the system has not done it by then.

### On an iPhone the system carries it

There is one background session, which Apple advises. With each task goes a text: which start of which transfer it
is, how often it broke, and how much was there. So an app that is woken knows what it is told of, before any of its
screens is there.

The system sends files only, and no bytes of the app. A form with a photo is written to one file before it is handed
over. The photo may be deleted then.

### On Android the app carries it, and a job keeps its process

Three go at a time, each on a thread, with the client of `fetch` (ADR-0114). There is **one job for all that need the
same**: with a title or without, over any network or one that costs nothing. So there are four jobs at most. The
system refuses more than 150 of an app, which an album has.

With a `title` it is a transfer that the user began, as Android 14 has them. It starts at once, takes as long as it
needs, and shows a notification with how far it is and a button that stops it. Without one it is an expedited job,
which has some minutes, and after that waits for the system.

### A file goes on only if it is still the same

A download that broke asks for the rest by `Range`, and with `If-Range` for what version of the file it has. For that
the server has to give a strong `ETag`. A date does only if it is older than the answer, as RFC 9110 asks: a file may
change twice in a second. Without either the file begins again. An iPhone does this by itself. If the server refuses
the rest there, as for an address that was signed for an hour, the whole is asked for by the request as it is now.

### It is tried ten times, and a network that is gone does not count

After an error it waits for half a second, and twice as long each time, which are eight and a half minutes in all.
With each byte that arrives it counts from the start. The answers 408, 429, 500, 502, 503 and 504 are errors of this
kind, and `Retry-After` is followed for up to an hour. Any other answer ends the transfer, and `answer()` has it: a 404
does not get better. With no network it waits, without a limit.

### What is kept is a log

Each change adds a line to one file, and the last line of a transfer counts. A crash leaves half a line, which is
left out. The file is written anew once it has more than twice as many lines as transfers. What an app deletes is
marked first, then deleted and then forgotten, for a film that nobody knows of would stay on the phone forever.

Places are kept from the folders of the app on, since an iPhone gives these another address with each version.

### `local_directory()` is for what no backup needs

It is a new one beside `data_directory()` and `cache_directory()`. On an iPhone the system leaves it out of backups by
an attribute, and on Android it is the one that the system has for this, `getNoBackupFilesDir`. There a backup of an
app has 25 MB, and one with a film in it would have nothing at all.

The log is there too. It has the requests as they were made, with what they sign in by.

### A test has all of it without a wait

`respond_with` answers for the server, `set_online(false)` takes the network away, `advance` lets the time of the app
pass and `relaunch` opens it again. The code that receives a file is the one of Android. A session (ADR-0133) has
the file that came, or how long it was if that is too much for a session, and not by which token it was asked for.

## Alternatives Considered

- **`DownloadManager`**, by which Android itself brings files. It writes to the external storage only, sends
  nothing, and shows a notification for each file unless the app has a permission for that.
- **A job for each file.** The 151st is refused, and each has a notification of its own.
- **WorkManager**, which Google advises for work like this. It is a library over the same jobs, and has none that a
  user begins.
- **A foreground service** for what the user began. Android 15 lets one for transfers run for six hours in a day.
- **A database for what is kept.** An app would have SQLite for some lines that are read once, all of them.
- **To carry it by the app on an iPhone too, and hand it over as the app leaves.** The app has some seconds then, for
  what may be a hundred files, and there would be two ways for each of them to end.
- **One notification for each transfer** on Android. The system wants one for each job, and the title of the first one
  and how many there are besides says enough.

## Consequences

### Positive

- With `examples/services` on a simulated iPhone (iOS 27.0) and an emulated phone (Android 17), 2026-12-28, release
  builds: a film of 3 MB was ended with the app after a quarter of it. The iPhone had the rest in its place six seconds
  later, with the app closed. On Android the job went on from the byte that was there. Both are tests of the project.
- An app that has a thousand transfers knows them 2.5 to 4.0 ms after it begins to open, in a test on a Mac M4, and
  starts one more in 18 µs.
- It adds 132,672 bytes to an iPhone app that asks a server already, and 166,464 bytes to an Android one (arm64,
  profile `ship`). An app without the crate has none of them.

### Negative

- **Who closes an app in the list of open ones ends its transfers on an iPhone.** They go on when the app is opened
  again. No app can change this. On Android the button of the list of running apps does the same.
- On an iPhone the system decides when a transfer begins that the app starts out of sight, and that may be much
  later. Each time that it wakes the app and this one starts the next file, it waits longer. So an album is started
  all at once, and thousands of small files are better one archive.
- Without a title Android may end a job after ten minutes, and gives an app that is seldom opened as much in a day.
- On a computer nothing goes on after the app has ended. It does when the app is opened again.
- What a network that costs nothing is, the system decides: to an iPhone, the hotspot of another phone costs.
- It was not tried on a phone in the hand, where the system is stricter than a simulator.

## Prior Art

- [Downloading files in the background](https://developer.apple.com/documentation/foundation/downloading-files-in-the-background)
  of Apple: one session, tasks that are started together, and an app that is woken for their end.
- [User-initiated data transfer](https://developer.android.com/develop/background-work/background-tasks/uidt) of
  Android, whose jobs a transfer with a title gets here, and the
  [time that other jobs have](https://developer.android.com/topic/performance/power/power-details).
- [`DownloadThread.java`](https://android.googlesource.com/platform/packages/providers/DownloadProvider/+/refs/heads/main/src/com/android/providers/downloads/DownloadThread.java)
  of Android goes on with a file only by its `ETag`, with `If-Match`. `If-Range`, of
  [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110#section-13.1.5), needs no second request if the file is another
  one.
- [`background_downloader`](https://pub.dev/packages/background_downloader) for Flutter has a transfer with its
  progress, and methods that pause and resume it. An app turns on a database for them as it opens. Here a transfer is
  known by its place, and there is nothing to turn on.

## References

- ADR-0114: The HTTP engine of Android 14
- ADR-0133: A session that is played again
- ADR-0136: What every second app needs
- [`JobSchedulerService.java`](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/apex/jobscheduler/service/java/com/android/server/job/JobSchedulerService.java),
  which has the limit of 150 jobs, and [backups of Android](https://developer.android.com/identity/data/autobackup)
- `crates/aratu-transfers`, `crates/aratu-metal/src/net/background.rs`, `crates/aratu-metal/tests/transfers.m`,
  `crates/aratu-android/tests/apps/TransfersTest.java`
