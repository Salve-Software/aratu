# ADR-0124: A test that uses the app by itself

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.4

---

## Context

An app is done when the tests that somebody thought of pass, and those open it on one phone, with short
words and a server that answers. What nobody thought of is found later, by a user: a button under the
keyboard of a small phone, a text that is cut when letters are twice as large, a screen that is empty and
says nothing, a panic when the last item is gone. A coding agent cannot even look at the app (ADR-0118).

Aratu draws everything itself, and `Headless` runs an app without a window and does what a person can
(ADR-0121). So a program can use the app on any phone, and it knows of each element where it is, what it
paints, what it hears and which line of the code made it (ADR-0073).

What a test says is believed. If it is wrong once, what was right gets changed.

## Decision

**A crate, `aratu-explorer`, and one line in a test**: `aratu::explorer::explore(run)`. It is the feature
`explorer` of `aratu`, which a new project has under `[dev-dependencies]`, with the test that calls it.

**It uses the app.** It does on each screen what was not done there yet, and prefers what led to something
new before. After a screen that it had not seen, the same control may do something else, so a screen
counts once for each one that it was reached from. Each new screen is looked at on six phones: the usual
one, dark, small, on its side, with text at 200%, and small with such text. There it is scrolled to its
end, and the app is ended and opened again as the system does. For each address that the app asks, the
server is also late, fails, and has nothing.

**It says only what is certain.** A rule that needs taste or a guess is not there. Colors are read in the
picture. Nothing is judged while it moves. What is found is done once more in an app that is opened as any
test opens it, with the fewest steps that still lead there, and is told only if it is there again. What is
meant to be so is left out by `allow(rule, file)`.

**It speaks as the compiler does.** One finding is what is wrong, the line with its marks, what to do,
where it was seen, a picture with a frame around it, and a test to paste that fails until it is repaired.
The same fault on six phones is one finding. The worst is first, and the first eight are told in full.

**It takes 1,500 steps, and more while the last 750 led to something new**: 6,000 and 10 seconds at most.
With steps the report is the same each time, so what was repaired is gone and nothing else came. An app
is explored with one pixel in a point and 20 frames in a second (`Headless::launch_coarsely`), and what
is found is confirmed as on a phone, with 3 and 120.

**What is only ugly it shows.** It leaves one picture with the first twelve screens on a small phone
with text at 200%, side by side, also if nothing is wrong. No rule tells what is a matter of taste, and
whoever looks at it sees it. Such a picture was taken of four of the trial apps, and each showed something
to repair (`docs/benchmarks/2026-12-26-agents.md`).

**What is said before it is known is wrong, too**, as what an app says when its server has nothing, while
the answer is on its way and has something in it. The rows of a database are the same: the first
screen of a new app says what it says of nothing, and the app is opened again with a slow disk once it
has something. It is told only if the words are nowhere on the screen in the end, and never if a list
goes on out of sight.

**What Aratu tells in development is a finding**, as that two items have the same key. That a signal is
read only once is told with proof: the words did not follow it, and are others once the app is opened
again. `take_warnings` gives both to a tool in place of the terminal.

**The inspector is in each build with debug assertions**, and no feature turns it on. So `cargo build` and
`cargo test` share the crates of the framework, and from an app that ships the linker leaves it out.

## Alternatives Considered

- **Rules that read the code**, as a linter does. They would tell that an icon has no name, but not that
  a text is cut, which depends on the phone, on the letters and on what a server answers.
- **Pictures to compare with.** `assert_looks_like` tells that something changed. It does not tell that the
  first picture was wrong, and a new app has none to begin with.
- **Touches at random points.** They need no knowledge of the screen, and most of them do nothing.
- **Seconds in place of steps.** It was so at first. On a Mac that was busy, 3 seconds were 1,793 steps of
  `components` once and 455 half an hour later, with other findings.
- **Warnings for what is doubtful.** The prototype told of a color of 2.9 to 1 and of 40 points in a grid.
  Nobody can tell which warning matters, and then all of them are repaired, or none.
- **Words such as "no" and "yet"**, to know a text that tells of nothing. Each language has others, and
  such a text is right once it is known.
- **Comparing each screen with itself after the app is opened again**, which would find a row that does not
  follow a change. A choice that is not kept looks the same as that. It is done only where Aratu told
  before that a signal was read once.
- **To tell of each canvas that is empty.** A pad to sign on is empty at first, and confetti is until there
  is something to cheer for. So it is told only if a screen reader has a name for what is there, and if
  nothing was ever drawn in it, also not after a finger went over one that hears fingers.
- **The inspector as a feature of `aratu-ui`**, as in the prototype. Three crates were built once more for
  the first test of a project.

## Consequences

It was tried blind on 81 mistakes, planted by a list of 38 kinds that was written before the first rule, at
places that a number chose, in nine examples and four trial apps. Each set was run once before
its misses were looked at: 5 of 25, 10 of 30 and 8 of 26. Of the 81, 12 change nothing that is seen, 10 are
a matter of taste, such as no gap between two texts, and 19 can only be known by who wrote the app, such as
a row that lost its tap. Of the 40 others this version finds 32, two of them only where the gallery of 35
components is explored one by one, as its own test does. A chart that always says that it has no data is
one of those that it cannot tell from what is meant. In the four trial apps, as they are, it finds
one thing: a temperature that is broken in two at 200%.

It found what the tests had not: in the examples, fields and buttons under the keyboard, rows over each
other at 200%, screens and texts that were gone after a restart, and controls smaller than a finger. In the
components, labels cut at 200%, a spinner that left its place in a column, and sheets that stayed after an
app had ended. In `aratu-ui`, a caret that was out of sight once the user made the text larger. The rule
for what is said too early came later, and found `examples/notes`: "No notes yet", for a moment, in an
app that has some.

In a debug build on an M4, 1,500 steps take 0.9 to 3.9 seconds of the processor, in the examples and in the
trial apps. To go on while something new comes took a third more in 14 apps, and showed 1,204
screens in place of 717. The app that a project begins with has nothing more to try after 238 steps, in 0.2
seconds. In the first build of a project the crate is 4% of the work, 26 of 649 seconds of the processor on
a Mac that was busy. A build after a change is as fast as without it. Not optimized the crate takes a fifth
of that, but each test 60% longer, and a test is waited for more often. An app that ships is the same to the
byte as before.

- What an app is meant to do is not known here. A button that does the wrong thing, a value that is old, and
  a page that stays open are for the tests of the app.
- Of a material of the system the picture has only the tint, painted over what is behind it. On iOS 27.2 the
  glass was photographed over white, black and green. With an opaque tint it has that color to within 16 of 255
  for black and white, while a red or a blue gets darker over black, by 46 in light mode. With half a tint over black
  it is lighter than the picture, by 65 in light mode and 15 in the dark. Without a tint it is judged as what is
  behind it. Where the system has no material, as on Linux, the `background` is judged.
- An app that asks a server is explored without an answer until its test gives one. It is told so.
- `aratu-explorer` reads what the inspector tells, so both change together.
- A rule can still be wrong in an app that nobody tried. Then `allow` leaves it out, and the rule gets a
  test with what is there on purpose, as those that were corrected here.

## Prior Art

- [UI/Application Exerciser Monkey](https://developer.android.com/studio/test/other-testing-tools/monkey)
  of Android: random touches on any app.
- K. Claessen and J. Hughes, [QuickCheck](https://doi.org/10.1145/351240.351266), 2000: a program
  that makes the tests, from what always has to hold.
- A. Zeller and R. Hildebrandt, [Simplifying and isolating failure-inducing
  input](https://doi.org/10.1109/32.988498), 2002: the least that still fails.
- [Technical details of AFL](https://lcamtuf.coredump.cx/afl/technical_details.txt): what led to
  something new is where the search goes on.
- [axe](https://github.com/dequelabs/axe-core): rules that promise no false alarm.

## References

- ADR-0047 (what an app keeps), ADR-0073 (the inspector), ADR-0118 (agents), ADR-0121 (what a test can do)
- `crates/aratu-explorer/`, `crates/aratu-ui/src/host/inspector/`, `crates/aratu-reactive/src/warning.rs`
