# ADR-0027: An accessibility tree from the elements

**Status:** Accepted
**Date:** 2026-12-20, amended 2026-12-28
**Version:** 1.13

---

## Context

Aratu draws everything itself, so a screen reader sees one view with nothing in it. VoiceOver and
TalkBack need each element that means something: where it is, what it is, its name, its value, and a
way to use it. Most of that is already known from the elements: a label's text, a tap handler, a
field's placeholder and text. Building and sending the whole description on every frame would cost
as much as the layout, and nobody uses it unless a screen reader runs. Tools that test apps and
voice control find what is on the screen the same way.

## Decision

**Shell.** `App::access` returns what is read, in reading order. An `Access` has an id, the part of
its frame in sight, in the window in points, a `Role`, a name and a value. A field also has its
selection, while it has the focus, and whether it hides what it holds. A scroll element is in the
sequence too, with its axis, how far it is scrolled and how far it can be, and what it scrolls
points at it by position. `App::assist` takes what an assistive technology asks of an element: to
activate it, to turn a page, to show all of it, to hold a text, to be marked.

**When.** `Cx::access_changed` says something may have changed, and costs a flag. While nobody
reads, that is all. While somebody does, the shell builds the sequence at most every 100 ms and
tells of it only when it differs from the last: a caret that blinks says nothing, and a tool that
waits for the screen to rest sees it rest.

**UI.** The host walks the element tree in order. A text is read by its content. An element with
`on_tap` is a button named by the texts inside it, joined with commas, which are not read again.
What has a name of its own gives that, and what would not be read by itself gives nothing, as one
that is hidden or not seen (version 1.10). A field is named by its placeholder and valued by its
text. One with a label of its own tells its placeholder while it is empty, as the systems' own
fields do: as its value on Apple's systems, and in its hint on Android (version 1.12).
`accessibility_label`, `accessibility_role` and `accessibility_hidden` change or drop what an
element exposes; an image is read only when named. Frames add the shift of each pane on the way down
and are cut by it, and an element with no size, or out of sight, is left out. Activating a button
runs its tap; activating a field focuses it; a page is 85% of what shows.

**Lists.** The elements of a list show one row after another. They are read in the order of the rows
and not of the tree, and an `Access` carries a number of the row besides the id, so that a reader's
cursor does not go with an element to another message.

**iOS.** The host view is an accessibility container. When UIKit asks for its elements it gets one
`UIAccessibilityElement` per element read, with the traits of its role and its frame in the
container. The same object stands for the same element for as long as it is read, as VoiceOver holds
on to the one it is on. `accessibilityScroll:` turns the page of the innermost scroll element around
it that goes that way: `Down`, `Left` and `Next` have the content go on, which is what UIKit's own
`UIScrollView` does with them. An element that takes VoiceOver's cursor is scrolled whole into
sight. `UIAccessibilityLayoutChangedNotification` tells of a change.

**Android.** A view over the window that draws nothing is the host of virtual nodes. The shell hands
it the whole sequence in one call, numbers in an `int[]` and names in a `String[]`, and it answers
the services from there without going back to native code. It takes clicks, both ways of scrolling,
`ACTION_SHOW_ON_SCREEN`, `ACTION_SET_TEXT`, selection, the clipboard, and steps over characters,
words and paragraphs; and it tells of focus, scrolling, what was written and what is selected. The
hidden view of the input method (ADR-0030) has the input focus, so asked for it, it points at the
field the user sees.

**The mark.** On Android the system draws the line around what is read, but not in a window whose
surface the app took. The host draws it, in the color and width the service set: one quad in a layer
above everything, placed like the element's pane and on its track while that glides (ADR-0036).

**States** (version 1.2). An element says whether it is checked, off, picked among others, or a
value to step, from closures read when a service asks, like its name: `accessibility_checked`,
`_off`, `_picked`, `_value` and `on_step`. On Android a checked or unchecked element is a `Switch`,
one that steps a `SeekBar` that scrolls forward and back, one that is off is not enabled and has no
click, a picked one is selected, and a value is the state's description. On iOS a checked one is a
toggle button, from iOS 17, with a value of 1 or 0; one that steps is adjustable, without the trait
of a button, and VoiceOver's swipes up and down step it; one that is off is not enabled. What is off
is not activated by a service, and an app keeps its own taps from it.

**Another screen** (version 1.3). Once a stack has slid another screen in, or back, the news the app
gives assistive technologies say so, and count as news even when what is read did not change since,
as it changes when the screen below goes out of sight, before the motion ends. VoiceOver gets
`UIAccessibilityScreenChangedNotification` and reads from the first element; on Android, a reader
that had its focus on the screen that left, or still has it, goes to the first element, after a
window state change.

**Lists** (version 1.4). What is read of a list says how many rows it has, and each element in a row
which row it is; TalkBack gets them as a collection and its items.

**Scroll elements on iOS** (version 1.8). Each is an empty `UIScrollView` with its elements inside,
as Flutter does it: it says how far it is scrolled and how far it can be, and that a list is one. It
takes no touch and shows no indicator, and when the system scrolls it the list goes along. There is
none until something asks for the elements. VoiceOver moves to the next element by itself, so what
is a page beyond the edges is told there too, and scrolled to when the cursor comes; until then
nothing followed the last whole row in sight. On Android a reader asks for a page instead, and what
is out of sight is left out.

**macOS** (version 1.6). A view of Aratu's covers winit's, takes no click, and has an
`NSAccessibilityElement` for each element read, scroll elements aside: a button, a heading, static
text, an image or a text field by its role; a check box with a value of 1 or 0 when it is checked
or not, a slider when it steps; not enabled when off, selected when picked. Each answers for its
frame in the screen's coordinates when asked, so a window that moves needs no news. A press or a
step from a reader goes into a queue and wakes the event loop, which does it for the app after the
next frame. The shell tells the elements after the first frame; once a reader has asked for them,
after each frame, when they changed, with `AXLayoutChanged`. Since version 1.7 the window's one view
is Aratu's (ADR-0055): it has the elements itself, and does what a reader asks when it asks.

**Actions with a name** (version 1.9). What only a gesture does, as a swipe on a row, is out of the
reach of who cannot see or make it. `accessibility_action` gives an element an action with a name,
and each element that is read inside of it offers it, unless it has actions of its own or is off.
The name goes with the element, and the number of the action in its list comes back. VoiceOver gets
a `UIAccessibilityCustomAction` for each, macOS an `NSAccessibilityCustomAction`, and TalkBack an
`AccessibilityAction` with a label. `components::swipeable` adds one for each of its actions.

**Fields** (version 1.11). VoiceOver tells a field, and one that is written in or hides its text, by
traits that have no public names. So UIKit's own fields are asked for theirs: the one that the
keyboard writes in, or one of the same kind that is never shown. They have none before there is a
reader. On macOS a field has the role of a text area if it takes several lines, the subrole of a
secure one if it hides what it holds, and says whether it has the focus. On Android a service may
give a field the focus and take it away.

**Links and tabs** (version 1.13). A part of a text that hears a tap is a link, and `tab_view` has tabs.
`Role::Link` and `Role::Tab` say the same of any element. Tabs that follow each other are put into a
bar by the shell, for a reader to say which of how many each is: an app cannot forget to say that
they belong together. The list that the app gives, and that its tests see, has no bars. On iOS a link
has its own trait, and the bar is an element that holds the others and has the trait of a tab bar. On
macOS a link has its role, and a tab is a radio button with the subrole of a tab. Android has no class
for either: a node takes the name of its role, in the language of the user, from the table of phrases
(ADR-0122), and the bar is a collection of one row.

An action comes back with the id of the element, also a scroll. The place in the list, by which it
was before, is another one as soon as something came or went that a reader was not told of yet: a
page that had just come in did not scroll on iOS.

## Alternatives Considered

- **AccessKit.** The common Rust layer, with adapters per platform. The versions at hand target
  objc2 0.5 on macOS, and there is no adapter for iOS among them.
- **A tree kept in step on every change.** It would cost a walk per frame with no reader; asking for
  it when the platform does keeps it free.
- **One accessibility element per glyph or per quad.** The scene has no notion of what a group of
  glyphs means; the elements do.
- **A real `View` for each element read, on Android.** Focus and events would come for free, at the
  cost of laying out a second screen on the main thread for as long as a service is on.
- **Answering each node from native code.** Every question of a service would go through JNI into
  the thread of the app, and wait for the frame it is on.

## Consequences

An app gets the same reading order, paging and names on both phones, and says nothing twice. With no
service on, the cost is one view on Android and a flag.

Since version 1.6, asked through System Events, the window of `examples/mail` on macOS 26.6.2 had
its inbox's heading, its count and a button for each row, named by what the row says; a press on
the first opened the message, whose flag was a check box that a press took from 0 to 1, and whose
back button was where it shows, 8 points from the window's left and 9 below its title bar. With no
reader, `list --auto` kept 81 to 116 µs of main thread a frame at its median. A reader's first
question gets the screen as it was at the first frame, and the next ones what it is.

Two readers check it from outside the app's code. `crates/aratu-android/test.sh` is an
instrumentation that uses `mail` by its nodes and events alone. `crates/aratu-metal/test.sh` loads a
library in the app's process on the iOS simulator that uses what VoiceOver gets. On 2026-12-21 both
passed on Android 17 and iOS 27.0: the title first and as a heading, rows in order, a page on and
back, the last row brought whole, a message opened and answered, and on Android writing, selecting
and stepping by words. TalkBack 17 itself, turned on in the emulator, put its cursor on the title of
the inbox and had the line drawn there. Nobody has listened to either on a phone.

Since version 1.2 the readers also find `mail`'s flag read as a switch that is off, then on once
activated, and its answer's send off until something is written. Not there: what a new screen is
called when it opens beyond its first element, steps by line and by page, and a reading order other
than that of the tree. Since version 1.3 the Android reader finds its focus at
the start of the message it opens.

Since version 1.5 a text that is selected but not written is read as a text: TalkBack gets an
`android.widget.TextView` that is not editable, VoiceOver static text whose activation focuses
nothing, and both readers check it on a message. The Android shell tells services nothing before the
app has begun. An activity started again, as the reader does after `mail` is replaced while in
front, said its screen was empty in the meantime, and the reader, which had found the title in the
window that was going, read that empty one; `test.sh` now stops `mail` before it replaces it.

Since version 1.9 both readers also write a note in `examples/notes` and delete it with the action
of its row, on Android 17 and iOS 27.0.

## Prior Art

- [How AccessKit works](https://accesskit.dev/how-it-works/): nodes with a role each, which a
  toolkit gives to an adapter for each platform. It is the first of the alternatives above.
- [`SemanticsNode`](https://api.flutter.dev/flutter/semantics/SemanticsNode-class.html) of Flutter:
  a tree for readers, apart from what is painted.
- [The trait of a tab bar](https://developer.apple.com/documentation/uikit/uiaccessibilitytraits/tabbar) in UIKit,
  for what holds an ordered list of tabs and is no element itself.
- [`NavigationBarItemView`](https://github.com/material-components/material-components-android/blob/master/lib/java/com/google/android/material/navigation/NavigationBarItemView.java)
  of Material for Android tells a tab by the name of its role and its place in a collection. The name is
  kept where [`AccessibilityNodeInfoCompat`](https://developer.android.com/reference/androidx/core/view/accessibility/AccessibilityNodeInfoCompat)
  has it.

## References

- [ADR-0026](adr-0026-text-input.md), [ADR-0030](adr-0030-an-activity-of-our-own-on-android.md),
  [ADR-0036](adr-0036-coasting-told-ahead.md)
- `crates/aratu-ui/src/host/access.rs`, `crates/aratu-ui/src/host/focus_ring.rs`,
  `crates/aratu-metal/src/uikit/{access,scroller}.rs`, `crates/aratu-metal/src/appkit/access.rs`,
  `crates/aratu-android/java/dev/aratu/AccessView.java`
- `crates/aratu-android/tests/apps`, `crates/aratu-metal/tests/accessibility`
