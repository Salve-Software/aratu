# ADR-0055: An AppKit host of our own on macOS

**Status:** Accepted
**Date:** 2026-12-22
**Version:** 1.0

---

## Context

macOS was the last Apple system whose window came from winit (ADR-0004). Frames there were already
paced by our display link and shown by our backends (ADR-0005, ADR-0009); accessibility hung on
winit's view from outside, as a second view over it (ADR-0027).

In [nitro-ui-desktop-bench](https://github.com/imranbarbhuiya/nitro-ui-desktop-bench) the Aratu arm
took 47.9 MB against 43.2 of the AppKit one, though its own process had 38.5. The rest was
`com.apple.SafariPlatformSupport.Helper`, a process of 9.7 to 12 MB that macOS starts for the input
context of a view, to offer passwords and codes. winit's view answers `NSTextInputClient` and so has
an input context from the first key window on, whether anything takes text or not.

winit also drew the first frame after the window was in, so the window could be seen empty, and it
does not say which link opened the app.

## Decision

**`aratu-metal::appkit` opens the window**, and `aratu-shell::apple` runs the app on macOS as it
does on iOS.

- **One contract for both.** `aratu_metal::host::Host` is what UIKit's and AppKit's sides call:
  geometry, touches or the mouse, keys, what input methods write, what readers ask, links and where
  the app stands. `State` in `aratu-shell/src/apple.rs` implements it once; `apple/ios.rs` and
  `apple/macos.rs` have what differs.
- **An input context while a field takes text, and only then.** `inputContext` answers nil until
  `edit` gives the view a field. A key goes to the input method first if there is a field, and
  straight to the app if there is none.
- **The first frame before the window.** The view, its layers and a frame are there when
  `makeKeyAndOrderFront` is called.
- **What another process starts comes to the front by itself.** The system does it only for what it
  opens itself, whose parent is `launchd`. AppKit tells whether a window can be seen only when that
  changes, so the host looks once more, a second after it opens.
- **Elements for readers are made when a reader asks**, from the same list UIKit gets, and are kept
  until what is shown changes.
- **A menu bar** with what every app has: about, hide, quit, close, minimize and zoom.
- **winit stays for Linux and Windows.** With the feature `wgpu`, `Backend::Wgpu` still opens its
  window on macOS, to compare with, and it keeps that shell compiled where it is developed.

## Alternatives Considered

- **Overriding `inputContext` of winit's view at run time.** A few lines, on a class we do not own,
  whose IME code expects the context to be there.
- **A change to winit.** It would help every user of it, but the view, the menu, the links and the
  order of the first frame would still not be ours, and 0.30 is what wgpu's examples and ours build
  against. It can still be proposed there.
- **`NSTextField`s over the content for text**, as on iOS (ADR-0026). AppKit's field editor would
  bring its own drawing and undo; the caret, the selection and the layout are already ours, and
  `NSTextInputClient` asks for little more than the text and the caret's place.

## Consequences

MacBook Pro M4 (`Mac16,1`), macOS 26.6.2, `ship`, 2026-12-22:

| | winit | Own host |
| --- | ---: | ---: |
| The suite's app and its helpers, 6 s after it opens | 38 + 9.7 to 9.9 MB | 38 MB, no helper |
| Binary of `bench/rivals/xplat`, the same code but for the host | 3,147,744 B | 3,061,872 B |

- `crates/aratu-shell/tests/window.rs` opens a window and sends it keys, clicks and new sizes, one of
  them less than `Config::min_size`. It takes the keyboard for half a second, so it runs only when asked for.
- **The host is ours to keep**, some 900 lines. There is one window; full screen beyond what the
  window's buttons do, an Edit menu for fields and the key bindings of `NSResponder` are missing.
  Copy, cut, paste and select all work by their shortcuts, as before.
- Links reach an open app and one the link starts.
- **Focus moves when a field starts or stops taking text**: AppKit reads a view's input context only
  when it becomes first responder, so the view resigns and takes it back.
- Before macOS 14 there is no `CADisplayLink`: the shell then draws through Metal and ticks by
  itself, as with winit. It was not run there.

## References

- [ADR-0004](adr-0004-wgpu-and-winit-as-the-starting-point.md),
  [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md),
  [ADR-0026](adr-0026-text-input.md),
  [ADR-0027](adr-0027-an-accessibility-tree-from-the-elements.md)
- `crates/aratu-metal/src/host.rs`, `crates/aratu-metal/src/appkit.rs`,
  `crates/aratu-shell/src/apple.rs`
