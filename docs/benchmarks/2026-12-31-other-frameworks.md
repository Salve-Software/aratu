# The same app in Aratu and in React Native, by the same models

**Date:** 2026-12-31
**Machine:** MacBook M4, macOS 26.6.2; the apps were used on an emulator of Android 17, arm64.
**Models:** a medium and a small one of one vendor wrote the apps, and a large one used them, all in the coding
agent of that vendor.
**Versions:** Aratu of `develop` on 30 and 31 December, after 0.2.0. Expo 58, React Native 0.88.2.

We know that a coding agent which has never heard of Aratu finishes an app with it. A team that chooses asks another
thing: is the app as good as one with a framework that the model knows from its training?

## Method

**One request, `habits`** (`bench/agents/habits.md`), the same but for the lines that say what the project is: three
tabs, a form, a ring that is drawn and moves, reminders of the system, a calendar with a swipe, an undo, and all of it
kept. Each framework begins as its own users do: `aratu new`, and `npx create-expo-app` with what it brings, among it
a router and Reanimated. The one with React Native may take more from npm. Both may look things up on the web. What
the new project has is installed, and Aratu was built once, before the time begins. Nobody has a phone or a screen
while they write, and nobody answers questions.

**What counts is what is wrong in the finished app.** A list of 26 checks was written from the request before any app
was made (`bench/agents/checks/habits.md`). Each app was built as for a store, got the same name and was put on a
phone that had not seen it. A tester went through the list by touch, pictures and the clock of the phone, for 15 to 32
minutes. It was told neither who had made the app nor with what, that each error that is real counts for it, and each
that is not against it. What it found outside of the list is told apart.

## Results

| | Aratu 1 | Aratu 2 | React Native 1 | React Native 2 |
| --- | ---: | ---: | ---: | ---: |
| **A medium model** | | | | |
| Checks right, of 26 | 26 | 26 | 25 | 24 |
| partly | | | 1 | 2 |
| Other errors | 1 | 1 | | 1 |
| Minutes | 7.9 | 8.1 | 10.2 | 11.2 |
| Tokens written | 38,000 | 39,000 | 70,000 | 64,000 |
| Lines, without tests | 759 | 717 | 1,363 | 1,494 |
| Tests of its own | 11 | 14 | 16 | 17 |
| **A small model** | | | | |
| Checks right, of 26 | 25 | 25 | 24 | 25 |
| partly | 1 | 1 | 2 | 1 |
| Other errors | 1 | 1 | 2 | 2 |
| Minutes | 7.5 | 8.2 | 18.8 | 14.7 |
| Tokens written | 78,000 | 79,000 | 167,000 | 140,000 |
| Lines, without tests | 634 | 631 | 2,066 | 1,815 |
| Tests of its own | 8 | 10 | 35 | 26 |
| The app, as an APK for arm64 | 4.7 MB | 4.7 MB | 37 to 41 MB | 37 to 41 MB |

"Other errors" are what the tester met outside of the list and what a user would call wrong. Small things of looks
are told below, and not counted.

## What was wrong

**Aratu, medium model.** Nothing of the list. In both the day of an app that is open did not follow a clock that is
set to one minute before midnight, as the testers did. That was an error of Aratu, and is repaired since.

**React Native, medium model.** The reason why a habit without a name is not kept is behind the keyboard (1), or there
is none (2). After a swipe to the month before, the days are eight points left of their weekdays and the first column
is cut (2). In an app that was left open into the next month, the name of the month before is over the days of the new
one (2).

**Aratu, small model.** No reason for a habit without a name (1). The calendar of an app that stayed open has no new day
until it is closed (2): its range was read once, as the samples of Aratu had it, and it goes on with the clock since.
Other days for a habit change what was due in the past, and with it the longest streak (1 and 2).

**React Native, small model.** The tabs have a crossed-out box where an icon belongs, and the clock of the phone is
white on white (1). Who opens the app in the minutes after the time of a reminder loses the one of that day (1).
Reminders come two to six minutes late (2). In an app that was left open into the next month, the calendar stays in
the month before (2). Other days for a habit change the past here too, and so does a habit that is deleted (1 and 2).

Small things that are not counted, in apps of both: names cut at 40 or 60 letters without a word, "Cancel"
that touches the title beside it, a switch or a time that is hard to read on its color, confetti cut at the edge of
its box, an undone habit at the end of the list.

## What it says

- **An app in Aratu was at least as right**, though the models have read a great deal of React Native and nothing of
  Aratu. All that is wrong in the four apps of each comes to 6 against 11. Three of the 6 were errors of Aratu
  itself, which are repaired.
- **It is done in less time**: three quarters of it by the medium model, and half by the small one. All four agents with
  React Native lost some of it to the same thing, a test that loads Reanimated, and two of them nearly all that they
  call lost. With Aratu it went to looking up how a function is called.
- **It is half of the code by the medium model, and a third by the small one.** A calendar with something for each day,
  a form that tells what is wrong, a message with an undo and a page that keeps clear of the keyboard come with Aratu,
  and with Expo each of them was written.
- **Most errors that are left are of two kinds**: what a day is in an app that stays open, and what a change means for
  the past. The others are of what nobody sees who writes without a screen: the keyboard over a line, an icon that is
  not there, a day that is cut.

## What it does not say

- One request, two runs of each, models of one vendor, and one phone, which is an emulator. The minutes of the same
  agent vary by a third.
- The request comes from who makes Aratu. It was written on 27 December for another round, before this comparison was
  thought of, and what the first round with it had shown was repaired in Aratu since then.
- The list is about what the request asks for. It does not count how an app feels under the finger, and nobody
  measured a frame.
- The apps were not used on iOS.
- Compose, SwiftUI and Flutter are not here yet.

## Repeat

`bench/agents/README.md` has it: `start.py` makes both kinds of projects, `test.py` prints what to ask of a tester, and
`hand/hand.py` is the hand that it uses the phone with.
