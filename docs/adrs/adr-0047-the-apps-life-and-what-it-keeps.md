# ADR-0047: The app's life, and what it keeps when the system ends it

**Status:** Accepted
**Date:** 2026-12-21
**Version:** 1.4

---

## Context

An app did not know whether it was in front or out of sight. It could not pause what only matters on
the screen, save a draft as the user leaves, or give memory back, and the systems expect all three:
iOS ends apps that hold too much in the background, and Android ends their processes whenever it
needs the memory, then starts them again when the user comes back, expecting the screen as it was.
What a user had written was lost each time.

## Decision

**Where the app stands is a signal.** `app_state()` reads it, as `safe_area()` reads the insets:
`Active`, in front and taking input; `Inactive`, in sight and not taking it; `Hidden`, out of sight.
The shells tell it from what each system says:

| | Active | Inactive | Hidden |
| --- | --- | --- | --- |
| iOS, the scene | did become active | will resign active, will enter foreground | did enter background |
| Android, the activity | resume | start, pause | stop |
| Desktop, the window | focused | not focused | occluded |

**An app opens as `Inactive`, since version 1.4,** until its system tells that it is active. Before, it was
`Active` from its first line on. iOS shows some of its dialogs to an active app alone, as the one that asks
to track, and does nothing for an app that asks a moment too early. A test has the same order: the screen is
described first, and then the app is active. What is read again when the user comes back from the settings,
as a permission, is not read twice as the app opens.

Android stops an activity after its window is gone, so the shell tells the app with the last view it
had. An activity may also be active before it has a window, and the app is told as it starts.

**Out of sight, or short of memory** (iOS's memory warning, Android's `onLowMemory`), the app lets go of
the images no element shows.

**Out of sight the GPU lets go too, since version 1.2.** The backends drop what they hold for the
scene: the layers' instances, the images' textures and the glyph atlas, and the blocks of memory
they were in. Vulkan does it when Android takes the window back, Metal when iOS puts the scene in
the background and when a desktop window is occluded; on the layers path the adaptive backend
drops Metal altogether. The next frame brings all of it back from the scene, which keeps it all.

**Texts are kept by the system.** `saved(key, initial)` is a signal like any other, that the system
keeps while the app is out of sight and gives back if it ends the process: as the activity's saved
state on Android, and as the scene's state restoration activity on iOS, an `NSUserActivity` with the
bytes in its information. It belongs to the screen that made it and goes with it, so only what is on
screen is kept. The keys and texts are written one after the other, each after its length, behind a
byte that says how.

## Alternatives Considered

- **Callbacks** (`on_background`, `on_save`). One more way to hear a change; a signal is read by the
  closures that already redraw, and an effect hears it as it hears anything else.
- **Values of any type**, through serde. A dependency in every app for what most keep as text: a
  draft, an id, a position, which the app turns into text as it likes.
- **Saving all signals**, as some tools do. What is worth keeping is the app's to say; the rest is
  made again by the screen.
- **A file of our own.** It would outlive a user who closes the app on purpose, which the systems'
  state does not; and it is written whether or not the system ends the app.
- **Keeping the GPU's memory**, for a quicker frame on the way back. A phone ends first the apps
  that hold the most out of sight, and the scene has all it takes to make that memory again.
- **Letting go of the window's drawables too.** They are what the system shows of the app while it
  goes, and what it shows first when it comes back.

## Consequences

On the Android 17 emulator, the activity's events came as the table says, out of sight with the
window already gone, and the app let go of its spare images there. In `examples/form`, a name and a
message were written, the app was sent home and its process ended with `am kill`: the new process
showed both. On the iOS 27.0 simulator the scene came in as inactive and then active; going out of
sight and the restoration activity were not checked there, as the device tool could not reach the
simulator.

Since version 1.3 Android's state goes to Java as an array, when the activity asks for it on the
main thread, which waits for the app for 1 s at most (ADR-0117). Only texts are kept, and a key
asked for twice keeps the last signal. Since version 1.1 Android's `onTrimMemory` is heard as well,
from the level of running low on; sent by `am send-trim-memory`, the app let go of its spare images.

Since version 1.2, a quad, a picture and a glyph drawn with Vulkan (validation layers on) and with
Metal held 1,245,184 bytes of the GPU's memory on Vulkan, and none once let go; drawn again after
the next sync, the pixels were the same. On the Android 17 emulator `examples/photo` went home and
came back with the same pixels; the emulator does not count the GPU's memory of a process. On the
MacBook M4, `examples/article --backend metal --count 400` took 42 MB, 40 MB minimized, with the
graphics memory of Metal from 1,408 KB and 2,288 KB compressed to 1,072 KB, and 42 MB again
restored, with the same pixels; the window's surfaces, 12 MB, stayed. iOS was built and linted,
and not tried by hand.

## Prior Art

- [Save UI state in Compose](https://developer.android.com/develop/ui/compose/state-saving):
  `rememberSaveable`, a state like any other that is there again after the system ended the process.
- Apple, [`requestTrackingAuthorization`](https://developer.apple.com/documentation/apptrackingtransparency/attrackingmanager/requesttrackingauthorization(completionhandler:)):
  the system asks nobody if "the app's state is a value other than" active.

## References

- [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md),
  [ADR-0025](adr-0025-images-as-pictures-with-a-texture-each.md),
  [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0117](adr-0117-an-app-inside-of-any-activity.md)
- `crates/aratu-ui/src/saved.rs`, `crates/aratu-shell/src/android.rs`,
  `crates/aratu-shell/src/ios.rs`, `crates/aratu-metal/src/uikit.rs`,
  `crates/aratu-vulkan/src/quads.rs`, `crates/aratu-metal/src/quads.rs`,
  `crates/aratu-shell/src/android/painter.rs`
