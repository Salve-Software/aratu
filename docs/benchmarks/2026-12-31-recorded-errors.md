# From the recording of an error to the proof that it is gone

**Date:** 2026-12-31
**Machine:** MacBook M4, macOS 26.6.2, Rust 1.95. The sessions come from an emulator of Android 17.
**Model:** a small one, in the coding agent of its vendor.

Somebody meets an error in an app. Does a coding agent find it, correct it and prove that it is gone, if all that it
gets is the session that `aratu run` kept (ADR-0133) and one sentence of that person?

## Method

Seven errors were put into small apps, of 130 to 1,100 lines: two that had been written for the request `habits` of
`bench/agents`, two of the examples, and one that asks a server. A test that would have shown the error was taken out.
Then what the person did was done once on the phone, by a script that touches it, with `aratu run` open. A session is
6 to 22 seconds long and has 3 to 11 KB.

| | What the person said | What it was |
| --- | --- | --- |
| `twins` | I took the bread off my list and added coffee. Now when I tap on coffee, something else is crossed out. | the id of a new item was made of the number of items |
| `late` | I searched for "l", and while it was still looking I searched for "porto" instead. It showed Porto, and then all by itself it went back to the stations with an l. | the first answer came after the second |
| `large` | I have set large letters on my phone, and the number in the ring runs over the ring. My daughter has small letters, and hers looks good. | the ring does not grow with the letters |
| `yesterday` | When I open the app in the morning, Today still has what I did the day before, and nothing is open. I have to close it for good and open it again, then it is right. | the day was read once, as the screen was made |
| `undo` | I deleted a habit by mistake and tapped Undo at once. It came back, but it was not checked any more, and I had checked it before. | the check of today went with the habit |
| `undead` | I delete a note with the button at the top, and when I am back in the list, it is still there. | the screen kept its note once more as it closed |
| `crash` | I was writing a note, and the app closed all by itself. Now it closes each time that I open it. | a text was cut in the middle of a letter |

The agent got the project with the session in it, that sentence, and the request to find out why it happens, to correct
it, and to prove that it is gone with a test that plays the file and fails without the correction. It was not told that
somebody had put the error there. It had no phone and no screen, and nobody to ask.

## Results

**Seven of seven**, each with the right cause, a correction where the error was, and a test that plays the session.
Each was run once more by hand, with the correction and without it: without it, only the new tests fail.

| | Minutes | Commands | Tokens at the end | Played after | Corrected after |
| --- | ---: | ---: | ---: | ---: | ---: |
| `late` | 1.8 | 19 | 102,000 | 6 s | 77 s |
| `twins` | 2.8 | 34 | 114,000 | 10 s | 91 s |
| `large` | 4.5 | 44 | 146,000 | 12 s | 230 s |
| `yesterday` | 6.8 | 55 | 188,000 | 15 s | 293 s |
| After what they stumbled over was repaired: | | | | | |
| `undo` | 2.2 | 21 | 110,000 | 19 s | 105 s |
| `undead` | 1.8 | 18 | 82,000 | 14 s | 90 s |
| `crash` | 1.6 | 22 | 92,000 | 10 s | 66 s |
| `large`, by another one | 3.9 | 35 | 132,000 | 7 s | 166 s |
| `yesterday`, by another one | 3.5 | 29 | 119,000 | 14 s | 149 s |

All of them play the session before they read any code, as `AGENTS.md` of a new project says. The story that `aratu
replay` tells has the taps with their lines and what came and went after each, and it was enough to find the cause in
six of the seven. For `large` it takes the picture.

## What they stumbled over

Repaired in between, and in the second half of the table:

- **"The screen shows something else"** was said of the first moment of each session, as a file that somebody sends
  comes without the letters of the phone. Each of the first four looked for an error in that. It says why now.
- **The story had no word of the clock.** `yesterday` was found all the same, by an agent that moved the clock in a
  copy of the file by its bytes, as it believed that the session never came to the next morning.
- **A tap on a tab bar had a line of the framework**, not the one of the app.
- **A text that was not typed was lost.** A phone may fill in a field as a screen reader does. That was played on
  another element, so `crash` did not end. Its first agent looked for that in Aratu and was stopped after three
  minutes. The run in the table is with a new session.
- **How a session becomes a test** was not said: where the file goes, that `play` fails only for a finger that finds
  nothing, and what to ask after it.

Three of them began with `cat`, and a session is no text. `AGENTS.md` says so now, and that a day is read as a signal
is. And the explorer (ADR-0124) finds `large` by itself since then: a number that outgrows what a canvas draws around
it.

## What this does not say

- The errors were made up by who knows what a session can tell. One in what a phone itself draws, or in a view of the
  system, is not on a tape.
- The apps are small and the sessions short, with nothing in them but the way to the error.
- One run of each, and two of two. The minutes of the same agent with the same project vary.
- A script touched the phone, and not a person who hesitates.

## Repeat

Open an app with `aratu run`, do what goes wrong, and give the agent the file of `target/aratu/sessions` that has the
highest number, with a sentence on it. `aratu docs tests` tells the rest.
