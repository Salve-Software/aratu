# ADR-0134: Sound and film from the player of the system

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

An app with an episode, a lesson, a bell or a feed of clips needed `unsafe` code for two phones. The
systems have what plays: `AVPlayer`, and `MediaPlayer` on Android. Around it there is what an app gets
wrong: a call that stops the sound and never gives it back, headphones that are pulled out in a train, a
lock screen that shows nothing, a feed whose clips stutter as it scrolls, and an app that is ended out
of sight.

## Decision

### The system plays, and Rust knows what comes of it

`aratu-media` is a crate behind the feature `media`. A `Player` is a few signals over a state machine in
Rust (`playback.rs`), which knows no system: what was asked, what was loaded, and what the system told.
Each load has a number, and what an older one still tells is dropped. A platform only opens, plays,
pauses, goes to a place and tells. So all that is subtle is tested without a phone, and
the same way for both.

`MediaPlayer` and not Media3: that is a library of 1 to 2 MB of Java for what a phone has already. The
price is under _Consequences_.

A player ends with the scope that made it, as everything here does. One that is made in a handler panics
in development, as nothing would end it. `Player::empty()` above the `stack` is for one that goes on from
screen to screen.

### Neither waits on the thread of an app

To load the first short sound took 5 to 18 ms in the emulator of a Mac, which is more than a frame, and some
calls of `MediaPlayer` wait for the network. So sounds have a thread, and players another one. Both outlive
an app, which on Android ends with its activity while the process goes on.

What an app still has at its end is given back then, and not after the pause that a running app takes: its
sounds, and the right to be heard.

### It is lost, and then it goes on

If the network goes while something plays, the player waits, tries again after 1, 2, 4 seconds and so on,
and as soon as the system tells of a network, and goes on from where it was. What could never be loaded
is `Failed`, with one of four errors. It loads again with the network, and does not begin to play by
itself.

### A film is a layer of its own

`video(player)` is a box with the view of the system in it: `AVPlayerLayer`, and a `SurfaceView` whose
surface the decoder fills. Nothing of Aratu draws a frame of a film, so 120 frames a second of a list
over a film cost what they cost without it. The view is made only once the film is wanted, so a feed of
posters is a feed of images.

The compositor of Android shows a view that was laid out again some frames later, and one that is moved
or scaled in the same frame. So there the view keeps the size that it had at first, and is scaled.

`autoplay()` plays with no sound while half of the film is on the screen and the list rests. A list that
is flung starts none of what passes by. Who asked for less motion sees the poster.

### In sight is a question for any element

`element.in_sight(part)` is a signal of `aratu-ui`: whether so much of an element can be seen, behind
nothing that scrolls or clips, on the screen in front. What does not ask for it pays for none of it,
as the linker leaves out what nobody calls (ADR-0121).

### One app is heard as one

A system gives the right to be heard to an app, so all players share one session (`session.rs`). They ask
for it as the first one is heard, and give it back half a second after the last one, so that the music
of another app goes on. While something still loads, that music plays on.

- A call interrupts, and what was heard goes on by itself after it.
- Another app that plays, and headphones that are pulled out, stop it for good.
- What is silent asks for nothing: a feed of clips leaves the music of the user alone.
- A `Sound` is short, loaded ahead and heard beside others, and is silent if the phone is.

### Out of sight only what says what it is

A player pauses as the app leaves the screen, unless `set_now_playing` said what the lock screen shows of
it. That needs `background-audio = true` in `Cargo.toml`, from which `aratu build` makes
`UIBackgroundModes` for iOS, and for Android a service, its two permissions and the one that keeps the
processor awake. Without the feature `media` it is an error, and without the key the app says in
development that it will stop.

On Android `PlaybackService` keeps the app alive in the foreground, as the system calls that. It stays
there for ten minutes after a pause, so that the lock screen can go on, and comes back to it before the
app asks to be heard: Android 15 refuses that to an app out of sight without one.

The lock screen counts the seconds by itself. It is told only of what it cannot know: another title, a
pause, another speed, or a place that is off by a second.

## Alternatives Considered

### Media3 (ExoPlayer)

It plays DASH, has a cache and gives the same on each phone, for 1 to 2 MB in every app with a sound, a
second build with Gradle or its classes repackaged, and Kotlin beside it. An app that needs it can put
its view in `native`.

### A decoder of our own, on the GPU

A film in a texture could be bent and faded like any element. It costs a copy per frame, the battery of
the hardware overlay, and all of protected content.

### A session for each player

Then a bell would end a song of the same app, and two players would take the right from each other.

## Consequences

### Positive

- An episode with a bar, a speed and the lock screen is 60 lines (`aratu docs episode`), and a feed of
  clips 40 (`aratu docs clips`).
- A call, headphones, a lost network and the lock screen are tested without a phone.
- An app without the feature has none of its code.

### Negative

- Google Play asks of each app with `background-audio = true` what it plays out of sight, with a film that
  shows it, before it takes the app.
- `MediaPlayer` differs from phone to phone: which files it takes, and how it goes to a place in some.
- Android has no captions, no choice of quality and no DASH here.
- A film is not faded, masked or bent with its parent, as other native views are not (ADR-0066).
- On Android two sounds one after the other have a moment of silence between them, and so has a loop of a
  file that is not made for it.
- Linux and Windows play nothing yet: a player there is `Failed(Unsupported)`.
- Files in the app are written once to its cache, as the players of the systems read files.
- The buttons that go 15 seconds on or back are there only if there is no next or previous one.

### Neutral

- The labels of the buttons on the lock screen are in 24 languages, and only in apps for Android with
  this feature.

## Prior Art

- [New `<video>` Policies for iOS](https://webkit.org/blog/6784/new-video-policies-for-ios/), by WebKit: a
  film with no sound may begin by itself once it can be seen, and pauses once it cannot.
- [Handling audio interruptions](https://developer.apple.com/documentation/avfaudio/handling-audio-interruptions),
  [Responding to audio route changes](https://developer.apple.com/documentation/avfaudio/responding-to-audio-route-changes)
  and [Manage audio focus](https://developer.android.com/media/optimize/audio-focus): what each system
  expects after a call, beside another app and as headphones are pulled out.
- [Media3](https://developer.android.com/media/media3), the first of the alternatives above.

## References

- ADR-0066: Native views between the layers
- ADR-0069: Services of the system in crates of their own
- ADR-0121: A test does what a person can
- ADR-0136: What every second app needs
- [Foreground service types](https://developer.android.com/develop/background-work/services/fgs/service-types)
  of Android, [what Google Play asks of them](https://support.google.com/googleplay/android-developer/answer/13392821),
  and [media playback](https://developer.apple.com/documentation/avfoundation) on Apple systems
