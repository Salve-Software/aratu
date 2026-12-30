# ADR-0160: A Recorder, and One Session for the Sound of an App

**Status:** Accepted
**Date:** 2026-12-29
**Version:** 1.0

---

## Context

A message that is spoken, a note beside a photo and an interview need a recorder. Both systems have one that writes a
file by itself. What is hard is around it: the permission, a call in the middle, an app that goes out of sight, the
music that plays meanwhile, and on iOS the one `AVAudioSession` that everything in the app shares. A player that is
started there with the category for playback ends a recording, and a recorder that gives its session back silences the
player. Kits of plugins have this as a known fault, as each plugin sets that session as if it were alone.

## Decision

`aratu-microphone` has a `Recorder`, which is made while a screen is described and ends with it. `start().await` asks
for the permission and records, or goes on after `pause()`. `stop().await` returns the file, and `discard()` deletes it.
`state()`, `time()` and `level()` are reactive. It is a crate of its own, as its permission is in an app only with it.

- **One format.** AAC with one channel, 44.1 kHz and 64 kbit/s in an `m4a`: both systems write it, and everything plays
  it. A minute has half a megabyte. There are no options until an app needs one.
- **A thread for the recorder.** To open a microphone takes a while on both systems. The thread also asks twenty times a
  second how loud it is, for bars that move with a voice, and whether something else has the microphone now. It ends
  with the recorder, and what nobody kept is deleted then.
- **A pause for all that comes between.** After a call, or as the app went out of sight, the state is `Paused`, what was
  said is kept, and the user goes on with `start`. No app records while nobody sees it.
- **A pause gives the microphone back.** On Android a `MediaRecorder` that is paused keeps it, and with it the green
  light. So a pause ends a file there, and `MediaMuxer` makes one of the parts at the end, with the sound as it was
  written.
- **Other sound stands still while it records**, that of the app as well as that of others, and goes on in a pause and
  at the end. On Android the focus of sound does all of that. On iOS and in tests the recorder tells the players.

### One session on iOS

`sound_session`, in `aratu-system`, is the only place that touches `AVAudioSession`. It knows whether players are heard
and whether the microphone is open, and finds the category and whether the session is active from both. While the
microphone is there the category stays `playAndRecord`, in which players are heard too. The session is given back when
neither needs it. In `aratu-media` a player that stands still for the microphone and for a call goes on once both are
over.

### In a test

The microphone of a headless app is as loud as `speak(0.6)` says, its time is that of `advance`, and `record_with` gives
the file. `begin_call()` is a call for players and recorder alike, so it is in `aratu-system` now, and still found in
`media`.

## Alternatives Considered

- **The recorder in `aratu-media`.** They share the session, and a note is mostly heard again. Every app that plays a
  sound would then have to say in the stores why it wants the microphone.
- **Samples instead of a file**, by `AVAudioEngine` and `AudioRecord`, with an encoder of our own. This is what a server
  needs that writes along while somebody speaks, and it comes when that does. For a file it is more code and more
  battery for the same result.
- **To record out of sight.** iOS allows it to an app that says so, and Android with a notification that stays. An app
  for interviews needs it. It is left out until then, as it is also what nobody expects of other apps.
- **Options for the format, the rate and the channels.** Each is a way to a file that one of the systems does not play.

## Consequences

### Positive

- A note is five lines, and is right in a call, out of sight and beside music without one more.
- An app that has no recorder has no permission, no text and no code of it.

### Negative

- There is no recording out of sight, and nobody hears the samples while somebody speaks.
- Neither Linux nor Windows records: `start` returns `Unavailable` there.
- On iOS it is not tried with a voice yet: the simulator listens to the microphone of the computer it runs on.

## Prior Art

- [AVAudioRecorder](https://developer.apple.com/documentation/avfaudio/avaudiorecorder) and
  [Handling audio interruptions](https://developer.apple.com/documentation/avfaudio/handling-audio-interruptions), by
  Apple.
- [MediaRecorder overview](https://developer.android.com/media/platform/mediarecorder) and
  [Manage audio focus](https://developer.android.com/media/optimize/audio-focus), of Android.
- [audio_session](https://pub.dev/packages/audio_session), a package for Flutter, whose text says how several plugins
  overwrite the session of each other.
- [expo-audio](https://docs.expo.dev/versions/latest/sdk/audio/) and [record](https://pub.dev/packages/record), for what
  apps ask of a recorder: a file in the cache directory, a pause, and how loud it is.

## References

- [ADR-0134](adr-0134-sound-and-film-from-the-player-of-the-system.md), ADR-0121
- `crates/aratu-microphone/src/recorder.rs`, `crates/aratu-system/src/sound_session.rs`, `examples/services/src/note.rs`
