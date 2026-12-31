# ADR-0136: What every second app needs

**Status:** Accepted
**Date:** 2026-12-27, amended 2026-12-31
**Version:** 1.2

---

## Context

Who comes from Expo or Flutter looks for what is there: NetInfo, KeepAwake, StatusBar, the eye beside
a password, the progress of an upload, a GIF, StoreReview. Aratu had none of them, so an app needed
`unsafe` code for two phones, or left it out. Each of these is small. What is not obvious about them is written here, one after the other.

## Decision

### A network is told, and never decides

`is_online()` is a signal: `nw_path_monitor` on Apple systems, `registerDefaultNetworkCallback` on
Android. It is true until the system says that there is none, and an iPhone that only _could_ have
one, `requires_connection`, counts as online. The watch begins with the first call.

The systems are wrong at times, behind a hotel's sign-in or a VPN. So no request is refused by it.
What an app would build with it, a request that is sent again, is a word of the request:
`fetch(request).wait_for_network()`. That always tries first. After an error it waits up to a second
for word that the network is gone, as this comes after the request that failed by it. Then it waits
for the network, and tries after a minute without a word. With a network there are three tries.

**A `POST` or a `PATCH` goes again only after `Unreachable`**, where no server can have it. For this
`Unreachable` had to be true: `NSURLErrorNetworkConnectionLost` was one, also after the server had
the whole request, and is `Other` now, as on Android. A conformance case holds both to it.

An image that no server answered for loads again as soon as the system tells of a network, and an
app writes nothing for it. The first image that is lost begins the watch. One whose request was on
its way as the network changed, from Wi-Fi to a mobile one, is asked for at once and never fails. A
server that answered without an image is not asked again.

### What the phone does for a screen ends with the screen

`keep_awake(when)` and `hide_system_bars(when)` are called as a screen is described, with a value or
a signal. They count who asks. The last one that leaves, or whose `when` is false, ends it. There is
no call that turns it off, so nobody can forget it. In a handler nothing would end it, and there it
panics in development and does nothing in a release. On a Mac the display may also go off while the
window is out of sight, as phones do by themselves.

### `safe_area` stays as it is with the bars

Without the bars the systems tell a smaller safe area, and what is laid out by it would jump: the
tools over a photo, and the page under it as a finger goes back. So `safe_area` says what it does
with the bars, for as long as they are hidden and while they fade. Android has that number,
`getInsetsIgnoringVisibility`. UIKit has not, so the last insets at the same size of the window are
kept until the bars are back. A photo fills the screen without `safe_area`, as it did before.

**Android is not asked to tell the way of the bars** (version 1.2). It tells each step of it to an app that listens,
and nothing here goes with them. In an app that also draws in the surface of its window, as ours do, they stayed on the
screen of Android 12, while the system took them for hidden. A plain app with both does the same, and one with either
of them does not. So nobody listens while the motion begins.

### A password that shows is still a password

`text_input` takes `revealed`, and `text_field(..).secure()` has an eye for it. Only what is drawn
and what a screen reader reads out change. The keyboard still has a field for a password, which
learns nothing, and the text is not copied. The eye is hidden again when the app leaves the front,
as the system keeps a picture of the app then.

### What is sent stays where it is

A request takes a file by its path (`Content`), alone or in a form. Beside its own text it keeps
what the app gave, by the place where it goes, and copies none of it. On Apple systems a file is
mapped, and joined with the text around it as dispatch data, which is an `NSData`. Android asks
native code for parts of up to 64 KB, on a thread that may wait for the disk.

`fetch(..).upload_progress(sent)` tells a signal from 0 to 1. Apple systems count what they sent.
Android tells what the network asked for, which is up to a buffer ahead of that.

### A frame of an image that moves is a still file

A GIF, a WebP and an animated PNG are lists of small pictures with a place, a time, and a word about
what stays under the next one. `aratu-image` cuts each picture out as a file of its own, which the
decoder that reads still images takes, and draws it on one canvas. While a frame shows, a worker
decodes the next one, and the app sleeps until it is due. The worker wakes it only for a frame that
is late.

**In sight is what `Placement` says**, and not only what is near: an image rests that is scrolled
away, clear, under another screen or in an app out of sight. It goes on from where it was. While the
compositor plays the way of a layer, every place on that way counts.

### A rating is asked for by the system, or in the store

`request_review()` shows the dialog of Apple systems, by `SKStoreReviewController`. StoreKit is
loaded by the first call and not linked. On Android it opens the page of the app in its store.

## Alternatives Considered

- **`waitsForConnectivity` of `NSURLSession`** for a request that waits. Android has nothing like
  it, and nobody would see it wait in a test.
- **A request refused while `is_online()` is false.** It would fail where it could have worked.
- **A guard that keeps the screen on until it is dropped**, as in Rust, or a pair of calls, as in
  Expo. The first is dropped in the line that makes it, and the second is forgotten.
- **`safe_area` that shrinks with the bars**, in step with their fade. The page would be laid out in
  each frame of a quarter of a second, twice for each photo, and everything in it would move.
- **A field for a password that becomes one for text while it shows**, as pages of the web do. The
  keyboard may learn the password then, and correct it.
- **`HTTPBodyStream` or a temporary file for `uploadTask(with:fromFile:)`** for a form with a video.
  A stream needs a thread and loses its length. A file writes the video to the disk once more.
- **The frames by index from Image I/O**, and `AImageDecoder_advanceFrame` on Android 12. For a WebP
  Image I/O begins at the first frame each time, and Android 11 would show a still image. That is
  two pieces of `unsafe` code, and one canvas is less than both.
- **A decoder for GIF of our own**, as for PNG. It would be in every app, and the systems have one.
- **All frames decoded at once.** 75 frames of 480 by 270 are 39 MB.
- **Google's library for a rating**, `com.google.android.play:review:2.0.2`. It brings 21 artifacts,
  1,838 KB, with resources and manifests that `aratu build` would have to merge.

## Consequences

Measured on a MacBook M4, macOS 26.6.2:

| | Before, or the other way | Now |
| --- | ---: | ---: |
| 300 MB posted: memory of the process | 321 MB | 18 MB |
| A frame of a WebP, 480 by 270, the last 5 of 75 | 86 ms | 0.9 ms |
| A frame of a GIF of that size | 1.0 to 1.6 ms | 0.5 to 0.6 ms |

An app that uses none of it has the frames that it had: 77 of them, with each instruction counted,
take between 0.1% less and 0.2% more. Its library grows: `libmail.so` as it is shipped has 4,303,024
bytes, from 4,265,376. Some 20 KB of that read and play images that move, and 7 KB send files.

- **Seen on no phone yet.** All of it compiles for both. `services.m` and `DeviceTest.java` look at
  the screen that stays on, the bars, the network and a GIF, and no one has run them.
- **A file that the app writes anew while it is sent** goes as it was on Apple systems. The kernel
  keeps the old bytes that are not sent yet, in memory: 185 MB of a file of 300 MB. On Android the
  request fails and says so. A conformance case allows both and nothing else.
- **An image is tried once for each word of the system.** One that is lost to a server that is down,
  or in a tunnel that the phone does not notice, waits for a button that sets `image_state`.
- **`wait_for_network` lives as long as the app.** A request that has to survive its end needs the
  background transfers of the systems, which is another thing.
- **A phone that has not shown its bars at some size of the window** has no insets to keep: an
  iPhone that is turned under a photo lays the photo out by the smaller safe area.
- **An image that moves begins anew when it is made for another size**, as when a phone is turned.
  It plays with less motion asked for too, as in browsers, and "Animated Images" of iOS 17 is not
  looked at. With a `tint`, and in a shadow of its shape, it is its first frame.
- **It takes more memory than a still one:** its file, a canvas of its whole size, and one frame
  ahead. That counts among the images that wait to be shown again (ADR-0025). A canvas past 4,096 by
  4,096 is refused, and the first frame shows.
- **The profile of colors of a WebP that moves is lost**, as it is not cut out with each frame.
- **Nobody tells an app whether the dialog for a rating was shown.** Apple shows it three times in a
  year at most.

## References

- [ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md),
  [ADR-0046](adr-0046-images-read-as-the-system-reads-them.md),
  [ADR-0050](adr-0050-the-systems-appearance.md), [ADR-0061](adr-0061-futures-on-the-uis-thread.md),
  [ADR-0065](adr-0065-http-by-the-system.md),
  [ADR-0069](adr-0069-services-of-the-system-in-crates-of-their-own.md),
  [ADR-0114](adr-0114-the-http-engine-of-android-14.md),
  [ADR-0122](adr-0122-words-of-the-framework-in-one-table.md)
- `crates/aratu-ui/src/net/{network,retry,upload}.rs`, `crates/aratu-ui/src/{held,bars}.rs`,
  `crates/aratu-ui/src/host/pictures/moving.rs`, `crates/aratu-net/src/body.rs`,
  `crates/aratu-image/src/movement.rs`, `crates/aratu-components/src/field/secret.rs`,
  `crates/aratu-system/src/awake.rs`
