# ADR-0143: An App Opens in Its Own Color

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.0

---

## Context

Until an app has drawn something, a phone shows a window that it makes by itself, from what is in the package.
It is there for a third of a second and more, and the app cannot change it.

On an iPhone that window was white, or black on a dark phone. On Android it was always light, by the theme
that the app had. An app that follows a dark phone opened on `#ededf6` for 400 ms and then went dark, which in a
dark room is a flash. An app with a color of its own had one on both.

## Decision

**`[package.metadata.aratu.launch]` has the color and an image, for both phones.** `background` and
`dark-background` have the names that they have in `Config`. As there, one alone is for both. `image` is an SVG
or a PNG, and `dark-image` another one for a dark phone.

**An app that says nothing opens on what it most likely shows.** With the feature `components` those are the
colors of `Theme::default()`, and else white and black. A test of the tool compares them with the theme.

**`aratu run` compares it with the app.** The colors of an app are known only as it runs. In development the app
tells them, and if they are not those of its launch screen, the tool says what to write in `Cargo.toml`.

**An SVG has its own size in points, and a PNG a third of its pixels.** The tool draws it for each kind of
display. Android shows an icon in a circle of 192 points since version 12, where a wide image would lose its
ends, so there it is made smaller until it fits.

The bars of the system have light icons over a dark color, and dark ones over a light color, from the start.

## Alternatives Considered

- **Reading the colors from the code of the app.** They are in a function, which may call any other. The tool
  would have to build the app for the computer, too, and run it.
- **The last picture of the app**, as phones show it for one that is still in memory. For an app that starts anew
  it may be of days ago, and looks ready when it is not.
- **A screen of the app that waits for it to be ready.** It is one more screen to wait for. An app that wants one,
  with a logo that moves, makes it as any other screen, and gives the launch screen the same color and image.
- **Only a color, as Apple asks for no logo there.** Its guidelines say that a launch screen is no place for one,
  unless the first screen has it. Android shows one always. It is left to who makes the app.

## Consequences

The example `components` was opened from the home screen in a test on the emulator of Android 17, light and dark,
with a picture of the screen every 40 to 300 ms. Before, there was `#ededf6` between the home screen and the app
in all twelve pictures of an opening. Now there is no color but that of the app.

An app has 2 KB more in its package on Android, and one with an image as much as the image has in its largest
size. On an iPhone the catalog of the icon has the color, too.

**The tool cannot tell for a release.** An app whose colors are changed later, and which nobody runs in
development, opens in the old one.

On Android 11 there is no circle, and the image has its own size. It was not tried there.

## Prior Art

- Apple, [Human Interface Guidelines:
  Launching](https://developer.apple.com/design/human-interface-guidelines/launching): a launch screen that looks
  other than the first screen makes a flash.
- Android, [Splash screens](https://developer.android.com/develop/ui/views/launch/splash-screen): the attributes
  of the theme, the circle, and that the window goes with the first frame of the app.
- [`expo-splash-screen`](https://docs.expo.dev/versions/latest/sdk/splash-screen/) and
  [`flutter_native_splash`](https://pub.dev/packages/flutter_native_splash) take a color and an image for each
  appearance and make the files of both phones. Neither knows the color of the app.

## References

- [ADR-0033](adr-0033-an-android-shell-of-our-own.md),
  [ADR-0050](adr-0050-the-systems-appearance.md)
- `crates/aratu-cli/src/launch.rs`, `crates/aratu-cli/src/apple/assets.rs`,
  `crates/aratu-cli/src/android/launch.rs`
