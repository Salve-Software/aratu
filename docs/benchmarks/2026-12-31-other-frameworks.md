# The same app in Aratu, React Native, Compose and Flutter, by the same models

**Date:** 2026-12-31
**Machine:** MacBook M4, macOS 26.6.2; the apps were used on an emulator of Android 17, arm64.
**Models:** a medium and a small one of one vendor wrote the apps, and a large one used them, all in the coding
agent of that vendor.
**Versions:** Aratu of `develop` on 30 and 31 December, after 0.2.0. Expo 58 with React Native 0.88.2. Compose of the
BOM 2026.03.01, with Kotlin 2.3.20. Flutter 3.50.4.

We know that a coding agent which has never heard of Aratu finishes an app with it. A team that chooses asks another
thing: is the app as good as one with a framework that the model knows from its training?

## Method

**One request, `habits`** (`bench/agents/habits.md`), the same but for the lines that say what the project is: three
tabs, a form, a ring that is drawn and moves, reminders of the system, a calendar with a swipe, an undo, and all of it
kept. Each framework begins as its own users do: `aratu new`; `npx create-expo-app`; Google's `android create`, with
the skill that Google has for agents; `flutter create`. Packages may be added, and things looked up on the web. What
the new project has is installed or built once before the time begins. Nobody has a phone or a screen while they write,
and nobody answers questions.

**What counts is what is wrong in the finished app.** A list of 26 checks was written from the request before any app
was made (`bench/agents/checks/habits.md`). Each app was built as for a store, got the same name and was put on a
phone that had not seen it. A tester went through the list by touch, pictures and the clock of the phone, for 12 to 32
minutes. It was told neither who had made the app nor with what, that each error that is real counts for it, and each
that is not against it. What it found outside of the list is told apart.

## Results

| A medium model | Right, of 26 | Partly | Errors | Minutes | Tokens written | Lines | Tests |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Aratu 1 | 26 |  | 1 | 7.9 | 38,000 | 759 | 11 |
| Aratu 2 | 26 |  | 1 | 8.1 | 39,000 | 717 | 14 |
| React Native 1 | 25 | 1 | 1 | 10.2 | 70,000 | 1,363 | 16 |
| React Native 2 | 24 | 2 | 3 | 11.2 | 64,000 | 1,494 | 17 |
| Flutter 1 | 24 | 2 | 1 | 10.0 | 64,000 | 1,678 | 32 |
| Flutter 2 | 25 | 1 | 1 | 11.2 | 65,000 | 1,740 | 37 |
| Compose 1 | 25 | 1 | 1 | 24.4 | 71,000 | 1,575 | 18 |
| Compose 2 | 26 |  |  | 30.8 | 81,000 | 1,610 | 28 |

| A small model | Right, of 26 | Partly | Errors | Minutes | Tokens written | Lines | Tests |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Aratu 1 | 25 | 1 | 2 | 7.5 | 78,000 | 634 | 8 |
| Aratu 2 | 25 | 1 | 2 | 8.2 | 79,000 | 631 | 10 |
| React Native 1 | 24 | 2 | 4 | 18.8 | 167,000 | 2,066 | 35 |
| React Native 2 | 25 | 1 | 3 | 14.7 | 140,000 | 1,815 | 26 |
| Flutter 1 | 22 | 4 | 2 | 19.7 | 179,000 | 1,857 | 45 |
| Flutter 2 | 24 | 2 | 2 | 15.0 | 131,000 | 1,591 | 27 |
| Compose 1 | 24 | 2 | 2 | 28.9 | 247,000 | 1,958 | 38 |
| Compose 2 | 25 | 1 | 2 | 30.8 | 185,000 | 1,725 | 25 |

| All four apps of each | Aratu | React Native | Flutter | Compose |
| --- | ---: | ---: | ---: | ---: |
| Errors | 6 | 11 | 6 | 5 |
| Minutes, a medium model | 8.0 | 10.7 | 10.6 | 27.6 |
| Minutes, a small model | 7.9 | 16.8 | 17.4 | 29.9 |
| Lines | 685 | 1,684 | 1,716 | 1,717 |
| The app, as an APK for arm64 | 4.7 MB | 37 to 41 MB | 19 MB | 8.2 to 9.1 MB |

"Right" and "partly" count the checks. "Errors" is all that a user would call wrong, also outside of the list, and each
once: a bar that is over a button is one error, and two or three checks see it. Small things are told below, and not
counted. "Lines" are without the tests.

## What was wrong

**Aratu, medium model.** Nothing of the list. In both the day of an app that is open did not follow a clock that is
set to one minute before midnight, as the testers did. That was an error of Aratu, and is repaired since.

**React Native, medium model.** The reason why a habit without a name is not kept is behind the keyboard (1), or there
is none (2). After a swipe to the month before, the days are eight points left of their weekdays and the first column
is cut (2). In an app that was left open into the next month, the name of the month before is over the days of the new
one (2).

**Compose, medium model.** No reason for a habit without a name (1). Nothing in the other.

**Flutter, medium model.** The bar with "Undo" lies over the button for a new habit for as long as it is there, and who
touches that button takes the delete back (1). No reason for a habit without a name (2).

**Aratu, small model.** No reason for a habit without a name (1). The calendar of an app that stayed open has no new day
until it is closed (2): its range was read once, as the samples of Aratu had it, and it goes on with the clock since.
Other days for a habit change what was due in the past, and with it the longest streak (1 and 2).

**React Native, small model.** The tabs have a crossed-out box where an icon belongs, and the clock of the phone is
white on white (1). Who opens the app in the minutes after the time of a reminder loses the one of that day (1).
Reminders come two to six minutes late (2). In an app that was left open into the next month, the calendar stays in
the month before (2). Other days for a habit change the past here too, and so does a habit that is deleted (1 and 2).

**Compose, small model.** No reason for a habit without a name (1 and 2). After a jump of the date the app stays on the
day before until it is closed, and at a real midnight it does not (1). Other days for a habit change the past (2).

**Flutter, small model.** The bar with "Undo" lies over the button for a new habit here too, and does not go away (1
and 2). Since Flutter 3.38 a [bar with a button][persist] stays until somebody closes it, unless the app says otherwise.
Other days for a habit change the past (1 and 2).

Small things that are not counted, with the frameworks that had them: names cut at 40 or 60 letters without a word (React
Native, Compose), an undone habit at the end of the list (all but Flutter), a grey "Save" without a word when no day is
chosen (Aratu, Compose), the sign of the framework or of the system in a notification (Flutter, Compose), "Cancel" that
touches the title beside it and a switch that is hard to see in dark mode (React Native), confetti cut at the edge of its
box (Aratu), a screen reader that is not told what is checked (Compose), a calendar that hardly grows with the letters
of the phone (Flutter).

## What it says

- **Aratu, Flutter and Compose are alike in what is wrong**: 6, 6 and 5 errors in four apps are no difference. React
  Native has 11. The models have read a great deal of the other three and nothing of Aratu. Three of its 6 were errors
  of Aratu itself, which are repaired.
- **With Aratu an app takes 8 minutes, by either model.** For the medium one that is three quarters of the time of React
  Native and Flutter, and for the small one less than half of it. Compose takes 28 to 30 minutes: a build and its tests
  take about one each time, and in both apps of the medium model ten went to one test that hung, which scrolled a list
  while the clock of the animations stood still.
- **It is less than half of the code**, and the small model writes about half as much until it is done. A third of the
  difference is in two places. The page with the calendar has 31 to 49 lines in Aratu, whose calendar shows something
  for each day, and 185 to 367 in the others. The reminders have 37 to 45, and 66 to 326.
- **The errors that are left are the same ones, whatever the framework.** In 7 of the 16 apps nobody sees why a habit
  without a name is not kept. In 7 of the 8 by the small model other days for a habit change its past. In 6 the day or
  the month of an app that stays open is not the one of the phone. The others are what nobody sees who writes without a
  screen: a bar over a button, an icon that is not there, a day that is cut.

## What it does not say

- One request, two runs of each, models of one vendor, and one phone, which is an emulator. The minutes of the same
  agent vary: a third run of the small model with Aratu, later that night, took 16.3, six of them for a test of its own
  that could not pass.
- The request comes from who makes Aratu. It was written on 27 December for another round, before this comparison was
  thought of, and what the first round with it had shown was repaired in Aratu since then.
- The list is about what the request asks for. It does not count how an app feels under the finger, and nobody
  measured a frame.
- The Mac built and tested other things beside the agents. The first in Compose was without a network for 79 seconds,
  which are in its time. The two medium agents with Flutter lost 19 and 18 minutes to a part of Android's tools that we
  had not installed: the first build failed after 12 and 13, and the second brought it in 6. That is taken out of their
  times. The small ones began with a project that had been built once, as all others.
- The apps were not used on iOS, and there is none in SwiftUI. A simulator has the clock of the Mac, and six of the
  checks set it to another day.

## Repeat

`bench/agents/README.md` has it: `start.py` makes the project for each of the four, `test.py` prints what to ask of a
tester, and `hand/hand.py` is the hand that it uses the phone with.

[persist]: https://docs.flutter.dev/release/breaking-changes/snackbar-with-action-behavior-update
