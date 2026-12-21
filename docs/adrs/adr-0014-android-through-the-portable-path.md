# ADR-0014: Android through the Portable Path

**Status:** Superseded by ADR-0033 and ADR-0039
**Date:** 2026-12-20
**Version:** 1.3

---

## Context

**Current Situation:**
ADR-0004 kept wgpu and winit as the path for every platform without a backend of its own. On
Apple platforms that path was replaced piece by piece (ADR-0005, ADR-0009, ADR-0011). Nothing had
run on Android.

**Problem:**
A mobile framework that runs on one of the two mobile platforms cannot be compared on the other.
The first thing needed there is a screen on a device or emulator, built from this repository.

**Requirements:**

- The examples run on Android from the same app code
- The build needs the Rust target, the NDK and the SDK's own tools, and nothing else
- What is specific to Android stays out of the UI crates

---

## Decision

**Superseded:** the shell runs its own loop in the activity (ADR-0033) and draws with a Vulkan
backend of our own (ADR-0039). Neither winit nor wgpu is built for Android. The APK without Gradle
stays.

**Android runs on the portable path**: winit with its `android-native-activity` backend for the
window and the input, and the wgpu backend for drawing.

- **An example is also a shared library.** Its `android_main` is the symbol the `NativeActivity`
  glue calls: it hands the activity to the shell (`set_activity`) and calls the same `run` as
  on every other platform. The symbol has to be exported, so these examples deny `unsafe_code`
  instead of forbidding it and allow it on that one function.
- **The shell** builds winit's event loop on that activity, drops the renderer while the
  activity is suspended, because the system takes the surface away with it, and reads the safe
  area as the window less the activity's content rectangle.
- **An APK without Gradle** (`examples/*/android/bundle.sh`): `cargo rustc --crate-type cdylib`
  with the NDK's linker, then `aapt2`, `zipalign` and `apksigner` from the SDK. The manifest
  declares `android.app.NativeActivity` and no code of its own.
- **Text** loads Roboto by path, like the interface font of the other systems (ADR-0007).

**Verified** on an emulator (Pixel 10 image, Android 17, arm64): `rects` draws its 1,000 quads
and `list` its 10,000 rows, with text, and scrolls and coasts by touch. Sent to the background
and opened again, `list` comes back in the same process with its screen where it was: the scene
is retained and only the renderer is made again. An emulator is not a device: no number from it
is recorded.

---

**Since version 1.1** the examples run in `AratuActivity`, which extends `NativeActivity` with an
input connection and the window's insets (ADR-0030), and share `examples/android.sh` and one
manifest. The rest of this record stands.

---

## Alternatives Considered

1. **`GameActivity`**: window insets and better input, but it needs Java code, an AAR and with
   them Gradle. To be weighed again when the insets are needed.
2. **A shell of our own first**, as on iOS: the roadmap has it for the control over input timing,
   but it is not what stands between Aratu and a first screen.

---

## Consequences

### Positive

- `rects` and `list` run on Android with no change to the UI crates
- A build is two commands and takes no project file

### Negative

- **The examples target API 34.** From API 35 the system draws an app under its bars and
  reports the whole window as its content rectangle, and `NativeActivity` gives no window
  insets: reading them takes JNI.
- **None of what was built for Apple's compositor exists here**: every changed frame goes
  through the GPU, paced by the swapchain. The native toolkits there do the same.
- **The life cycle is not handled beyond the surface**: the process was seen to stay after its
  activity was closed, and the app is not told when it goes to the background.
- **An exported symbol in the examples** is the one place outside `aratu-metal` where
  `unsafe_code` is allowed.

### Neutral

- Only `aarch64-linux-android` was built.

---

## References

- ADR-0004, ADR-0007, ADR-0011
- `crates/aratu-shell/src/desktop.rs`, `examples/rects/android/`, `examples/list/android/`
