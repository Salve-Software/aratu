# ADR-0121: A test does what a person can

**Status:** Accepted
**Date:** 2026-12-26, amended 2026-12-27 and 2026-12-31
**Version:** 1.3

---

## Context

Whoever writes an app knows by `Headless` whether it works, long before it is on a phone. What a test
cannot do is checked by nobody, and what it does in another way than a phone misleads.

Both happened. A tap on what was below the edge of a list said that it is not there. A text that no
field took was gone without a word. An app that saved in `on_cleanup` passed its tests, and a phone
calls nothing as it ends a process. A slow server, a photo, or what was shared could not be tested.

## Decision

**`tap` touches what a finger could, and says why it cannot.** To what is further down the page, or
under the keyboard, a finger scrolls first. An element may still be in a box that cuts it off,
beside the screen, or under another one, whose line is told. A row that is not made yet is not
looked for: the message of `tap` names `scroll_to`.

**`tap` waits for what still moves**, as on a screen that comes in: until the element stands still,
for two seconds at most. What moves without an end is not waited for.

**`scroll_to` has a finger.** It presses, drags and lifts, in as many drags as it takes, and goes
down where the drag is the page's: beside a map, and not on it. So it fails where a person would, on
a page that is locked, or with no place for a finger. It looks for a row that is not made yet
through each list, to the end and back, for 1,000 drags at most.

**What is on its way is waited for.** A list asks for more rows near its end, and a server or another
thread brings them. So `scroll_to` comes to rest at an end, and looks again before it says that a row
is nowhere.

**What other threads do takes no time of the app.** `settle` waits for them, and the clock of the app
stands still meanwhile. How long they take is up to the machine: with a clock that goes on, a message
that leaves after four seconds was there in one run and gone in the next. `background` has the moment
in which it was begun. The clock goes on for what moves, and for a server that `respond_after` made
slow.

**An app ends as its process does.** `relaunch` is its user, and `restart` the system, which gives
`saved` values back. In both the app hears that it is hidden, and then nothing more is called: no
`on_cleanup`, no timer, and no answer of a server that was slow.

**A server has a request before it answers.** `respond_after` asks the closure of the test at once,
and the answer comes after the delay. So a test counts all requests, also those that the app gave up
or did not live to hear of, as those of a search that asks at each letter.

**What an app asks of the system is noted, and the test answers.** Each crate has a function that
returns what was asked, such as `system::shared` and `notifications::notified`, and one that answers
with a closure, such as `camera::take_photos_with`, as `net::respond_with` did. It works as on a
phone where that finds mistakes: a notification without the permission is not shown, and who refused
a permission is not asked again. What a crate keeps goes with the phone of the test
(`on_test_phone`): it is there when the app opens again, and not in the next `launch`.

**No app pays for it.** Only `Headless` calls what looks for elements. A service asks whether it is
in a test, as before, by a value that only `Headless` writes. The linker sees in an app that nobody
does, and leaves out all that is behind the question. An `.await` there would keep it, as a state of
the future, so a test answers by the same `reply()` as the system.

## Alternatives Considered

- **`tap` does not scroll**, as in version 1.0, in Espresso and in Compose. `find` and `read` tell
  what is in sight, so a test can now tap what it cannot find, and what it found before may have
  moved. But in three of eight trial apps tests failed for it, and got a `scroll_to` before each tap
  that needed one. A person who looks for a button does that without a thought, too.
- **`tap` touches the place of the moment**, as until version 1.1. A screen comes in from beside the
  window, so a tap on its button right after the one that opened it touched nothing, and nothing was
  said. A trial app lost its first tests to that, and got a `settle` in each.
- **`tap` looks for rows that are not made yet**, as `scroll_to` does. A label with a mistake would go
  through each list of the screen before the test fails.
- **Scrolling as a screen reader does**, by an action, or to a position. It is quicker, and it works
  on a page that no finger can move.
- **Cleanups run as an app is closed**, as they did. It is tidy, and iOS never does it. Android does
  if its user goes back out of the app, but not if the system ends it.
- **An answer with a delay as a value** of `respond_with`. Each test that needs none would have to
  say so. `respond_after` is one call, and a delay is that of the moment in which a request is sent,
  so that an earlier one can be answered last.
- **All of it as methods of `Headless`.** `aratu docs tests` would have it in one place. But the
  crates with the services are over `aratu-ui`, and an app has only those that it uses.
- **A system that an app is given**, which a test replaces. Each app would have to pass it on.
- **Code for tests only with `debug_assertions` or a feature.** It would not be in an app for sure,
  but `cargo test --release` would hear nothing, or each app would have a line more in its
  `Cargo.toml`.

## Consequences

The new calls found two mistakes in `examples/notes`, which had passed its tests: an empty note
stayed in the list if the app was closed over it, and a note opened empty when the disk was slow, so
that what was written next replaced it.

An app that ships has nothing of it. On macOS, with `--profile ship`, `examples/services` had
3,120,672 bytes of code and has 3,120,264, and `mail` had 2,923,392 and has 2,921,436, for the
server of a test was in them before. `nm` finds no name of the code for tests. An `.await` in the
camera of a test had kept 4,456 bytes, until it answered by `reply()`.

Instructions of the process, in `--release` on a MacBook M4, the least of 20 runs: 4,934,944 before
and 4,932,081 now to mount 100 cards, and 13,170 and 12,773 for a frame of a list that scrolls. To
close an app of 100 cards in `Headless` takes 606,279 and 608,527, as it ends tasks and timers now.

- A test of a long page has a line more.
- A tap in the middle of a movement is a `tap_at`.
- A thread that waits for a timer of the app waits for `advance`. `settle` went on to the timer by
  chance, if the thread was slow enough.
- A test that touched something through a veil fails now. It says `tap_at`, or the veil lets touches
  through with `hit_test`.
- What only shows on Android as its user goes back out of an app, where cleanups do run, is not
  tested.
- Whoever writes the next answer of a service has to keep it free of `.await`, which nothing checks.
- A photo of a test is copied, as on a phone, so an app may delete what it gets.

## Prior Art

- [Actionability](https://playwright.dev/docs/actionability) in Playwright: what is clicked has to
  be visible, to stand still, and not to be under something else.
- [Guiding principles](https://testing-library.com/docs/guiding-principles) of Testing Library: a
  test says more the more it is like the use of the app.

## References

- ADR-0047 (what an app keeps), ADR-0065 (servers), ADR-0069 (services), ADR-0118 (agents)
- `crates/aratu-ui/src/headless/`, `crates/aratu-ui/src/host/way_to_show.rs`,
  `crates/aratu-system/src/test_phone.rs`
