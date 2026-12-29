# ADR-0135: An app follows what its user set for all apps

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.0

---

## Context

Both phones have settings for people whom motion makes sick, who cannot read thin letters, who need
more contrast, or who cannot read what something shines through. UIKit, SwiftUI and Compose follow
most of them with no word of the app. Aratu followed the size of the letters (ADR-0051) and light or
dark (ADR-0050), and nothing else. Whoever writes an app seldom thinks of the rest. So the framework
has to, and an app on a phone where nothing is set must not pay for it.

## Decision

**The shell says it**, with `App::set_preferences`, before the app starts and as something changes.
Four functions read it as signals: `prefers_reduced_motion`, `prefers_bold_text`,
`prefers_more_contrast` and `prefers_reduced_transparency`.

**No change is missed while an app is out of sight.** One that runs is told by the notifications of
`UIAccessibility` and `NSWorkspace`, and on Android by `onConfigurationChanged`, a `ContentObserver`
on the two scales of animations and a listener of `UiModeManager`. One that is out of sight may be
told late, or not at all: iOS suspends it, and Android holds back what it has for a cached process.
So both phones read all of it again on the one way back into sight, `sceneWillEnterForeground` and
`onActivityStarted`. What is told in between only comes earlier. An Android app asks other processes
for nothing before its first frame is drawn: until then it knows only what its own has, the weight
of the letters and whether animators run.

**Less motion goes by what an animation does on the screen.** An app says which number goes where,
and in what time, and not what moves by it. Aratu knows who reads the number. So at the end of the
flush in which an animation begins, it asks the closures that read it for five places on the way, as
it does before the compositor plays a motion (ADR-0034), and compares what they return:

| what it changes | what happens |
| --- | --- |
| place, size, angle or layout, by a spring or in less than a second | is at its end at once, and `then` is called in the same flush |
| the same in a second or more | plays: it tells the time, as a bar that fills |
| the same over and over, with `repeat` | rests where it begins |
| only how much of something is seen, or its color | plays |
| only an angle, over and over | plays: it says that something loads |
| a text, a `canvas` or an effect of the app | as what moves, but a `repeat` goes on |
| nothing, as nobody reads it | plays: it is a clock |
| whatever a finger had and let go | goes on from the speed of the finger, and does not bounce |

`.essential()`, on what `animate` and `repeat` return and on a `Transition`, has it play for all. Only
a canvas that is drawn on and on has to ask `prefers_reduced_motion`.

**What Aratu moves by itself fades in its place**: the screens of a stack, what comes and goes in a
`show` or an `each`, sheets, dialogs, menus and toasts. A row that folds makes room at once, and
leaves at once. What `animate_layout` moves is there at once, and a shared element does not go from
one screen to the other. A thrown list stops at its end, and one that is sent to a place, by
`scroll_to` or a tap on the status bar, is there at once. All that follows a finger still does: a
screen that is taken back, a sheet, a row, a list past its end. This is the same on all systems, as
iOS does it. Android turns its animators off, and most of its screens change by a cut.

**Bold letters come from the text system**, as their size does: it adds to the weight of each text as
it shapes it, and a change lays out again the texts that are there. Android says how much to add. For
iOS it is what Core Text returned for its own font on macOS 26.6.2: 400 becomes 600, 600 becomes 800,
and what is lighter than 350 gets 100 more. The lines of an icon get thicker by a fifth for each 100,
as those of SF Symbols do: 1.34 to 1.40 times from 400 to 600, by measure.

**More contrast is worked out, for any theme**, by WCAG 2.2: each text of the theme gets at least 7 to
1 on its background, its surface and its field, and lines and bars get 3 to 1. A color goes toward
that of the text until it has it, and one that had it stays. In the light theme the muted text goes
from 4.7 to 7.1 on the field, where it has the least, and the border from 1.1 to 3.0. What was told
from the page by a faint fill alone, as a second button, the ground of segments, or a dialog over a
dark app, gets a line around it. What cannot be chosen keeps 3 to 1.

**A `material` becomes the `background` of its element**, made solid over the color of the window, and
its tint or that color if it has none. Its view of the system is taken away, not covered. The border
of the element shows then, which is under the view otherwise.

**A test sets each**, before the app opens and while it runs. An exploration has two more phones: a
small one with bold letters, and one with more contrast, less motion and nothing that shines through.
On the second, a `repeat` that goes on and that only a canvas or an effect reads is a finding.

## Alternatives Considered

- **In the `View`**, where the size of the letters is. Each call of the app copies the view and
  compares it, so what changes once a year would take 26 instructions of each frame.
- **A word at each animation**, as SwiftUI and React Native have it for what an app moves. Nobody
  writes it, and the default is then the wrong one.
- **All animations at their end**, as Android does. Spinners stand still, colors flash as a list
  begins to scroll, and an app that measures time with an animation loses it.
- **What moves by few points plays.** WCAG 2.3.3 has no such number, and one who asked for less motion
  did not ask for small motion.
- **A closure for each condition in what moves.** It would be run in each frame of all apps.
- **Bold by drawing each letter thicker.** Its words keep the width of thin ones, and look smeared.
  Only a family that has no heavier face gets it, as it did for bold.
- **Colors for more contrast in `Theme`, for the app to write.** No app would have them.
- **A line around each control that is transparent until it is needed.** It would follow a change at
  once, for one more effect in each control of each app.

## Consequences

- **An app on a phone where none of it is set runs no more in a frame than before**: 4,657
  instructions while a box moves, as before, and 10,676 while a finger scrolls a list, 2 fewer. One in
  which a screen slides takes 11,827 and took 12,032, as its shade no longer reads the same signal
  twice. An animation takes 19 more as it begins, and a text 12 of 7,540 as it is mounted. Counted one
  by one, in an optimized build on an M4.
- **The lines around faint fills, and a wheel that does not fade, come with the next control that is
  described**: those on the screen while the setting changes get only the colors at once.
- **Colors of the app's own do not change.** `prefers_more_contrast` is for them.
- **A number that counts up on the screen is at its end at once** if it takes less than a second, as
  nobody can tell what a text means by it. `.essential()` has it count.
- **Something that slides for a whole second still does.** The time is all that tells it from a bar
  that fills.
- **Transitions keep what they were when they were described.** One that was there before the setting
  changed leaves at once, and one from before it was taken back still fades.
- **On Android more contrast comes just after the first frame** of an app that opens, and so do removed
  animations if only those of the windows are off. To wait for the other process would make each app
  open later, on each phone.
- Android has no setting for what shines through, and Aratu has no material there. Linux and Windows
  tell nothing yet: an app there runs as if nobody had set anything.
- **Seen on no phone yet.** Both are compiled, and tests set what the shell would say.

## Prior Art

- [WCAG 2.2](https://www.w3.org/TR/WCAG22/): 1.4.6, 1.4.11 and 2.3.3.
- [Media Queries 5](https://drafts.csswg.org/mediaqueries-5/#mf-user-preferences):
  `prefers-reduced-motion`, `prefers-contrast` and `prefers-reduced-transparency`, after which the
  functions are named.

## References

- [ADR-0034](adr-0034-animations-baked-into-the-scene.md),
  [ADR-0050](adr-0050-the-systems-appearance.md),
  [ADR-0051](adr-0051-text-as-large-as-the-user-asks.md),
  [ADR-0094](adr-0094-materials-of-the-system-behind-elements.md),
  [ADR-0105](adr-0105-screens-that-change-in-other-ways.md)
- `crates/aratu-shell/src/preferences.rs`, `crates/aratu-ui/src/animation/less.rs`,
  `crates/aratu-ui/src/host/less_motion.rs`, `crates/aratu-components/src/theme/contrast.rs`
