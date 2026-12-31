# ADR-0050: The system's appearance

**Status:** Accepted
**Date:** 2026-12-21, amended 2026-12-26 and 2026-12-31
**Version:** 1.3, the bars of Android 11

---

## Context

Phones and Macs show things light or dark, as the user chooses or as the hour does, and apps follow:
their colors, the window behind them and the bars of the system over them. An app had no way to know
which, the window was cleared with one color, and Android's bars took their icons from that color
alone: an app that turned dark by itself would have had dark icons on a dark bar.

## Decision

**The view says how the system shows things.** `View` has an `appearance`, light or dark, read by
each shell where it reads the rest of the view: from the window's theme on the desktop, from the
trait collection's interface style on iOS, whose change asks for a layout, and from the night of the
configuration on Android, whose change the activity now takes as it takes a turn, with `uiMode` in
the changes it handles, rather than being made again. A change comes as `Input::Resize`, a view that
changed.

**`aratu_ui::appearance()` is a signal**, set before the screen is built so that the first frame is
in its colors. What reads it follows: texts, backgrounds, and now borders and the text of a field,
whose color the field takes when it is reactive, with its placeholder, caret and selection.

**An app follows the system only if it has dark colors.** `Config::dark_background` is the
window's color while the system is dark. With it the window is cleared in the appearance's color and
Android's bar icons stand out from that color; iOS turns its own bars by itself. Without it the app
is light: `appearance()` stays light, UIKit is kept light for it, and the bars are those of its
background.

**An app may choose for itself** (version 1.1). `set_appearance` takes light, dark, or nothing,
which follows the system again. The choice comes back to the app in the view, as the system's does,
so the elements, the window behind them and what the system shows over them change together. iOS
gets it as the style of the window, macOS as the appearance of the application, and Android in the
theme of the activity and the icons of the bars, which already followed the view. The app says it
again each time that it starts. The keyboard of Android is an app of its own, and follows the system
only. Android 11 keeps dark icons as long as the theme with which the app starts asks for them, whatever
the window says later. So what the theme asked for is taken back there (version 1.3): the clock of a
dark app was dark on dark in a light system.

**A text with no color can always be read** (version 1.2). It is black or white, by what is behind
the app in the appearance of now, or `Config::text_color` and `dark_text_color`. So are icons, and
what is written in a field. Black was the default before, on the dark background of an app that had
one. The host keeps the color once, and which labels were given none in a byte of each: a change
goes over the labels, and no text pays for a signal. `Theme::config()` of the components gives an
app the four colors in one line.

## Alternatives Considered

- **The night mode that Android keeps for an app**, `setApplicationNightMode`. The window that shows
  before the app would have its colors too. It is there from Android 12 on, and an app that no
  longer chooses would stay as it was.
- **The color of a text by the box behind it**, as Compose has it. Each box would tell what is in
  it, at each mount, for the few texts that stand on another color than the app and have none.
- **Themes the framework switches between.** It would have to know every color of the app; a signal
  already makes any property follow, and the app says where.
- **Every app following the system.** An app written in light colors would keep them, while the
  keyboard, the menus and the bars around it turned dark.
- **The activity made again on a change**, Android's default. The process keeps the app, but the
  activity, its window and its surface are made anew, and the first frame waits for them.

## Consequences

The tests have a background and a border in the colors of a dark system from the first frame and
then follow it back, a field whose color follows a signal write and hint in it, and an app without
dark colors shown light whatever the system.

On the Android 17 emulator `examples/form`, which has both palettes, went dark and back while open,
in the same process: its background, texts, fields, placeholders, button and the icons of the status
bar followed. `examples/mail`, which has light colors only, stayed light with dark icons while the
system was dark. The desktop and iOS were built and linted, and not tried by hand.

`examples/components` has the choice in its page of settings. Tests inside of it on iOS and Android
take each one and look at the pixels of the app, and at the icons of the bar on Android.

Not there: the size of text the user asks for, and colors from the system's own palette.

## References

- [ADR-0011](adr-0011-a-uikit-host-of-our-own-on-ios.md),
  [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0047](adr-0047-the-apps-life-and-what-it-keeps.md)
- `crates/aratu-shell/src/lib.rs`, `crates/aratu-shell/src/android.rs`,
  `crates/aratu-shell/src/ios.rs`, `crates/aratu-shell/src/desktop.rs`,
  `crates/aratu-metal/src/uikit.rs`, `crates/aratu-ui/src/host.rs`, `examples/form`
