# ADR-0133: A Session That Is Played Again

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.1

---

## Context

Somebody uses an app and something goes wrong: a jump, a wrong word, a crash. It takes ten sentences to tell it to
who can repair it, and the rest is guessed.

Layout, text, gestures, animation and drawing are all Aratu's, and run without a window (ADR-0121). So what was done
on a phone can be done again on a computer, call by call, with the line of code of each element. An app has to do
the same again when it gets the same, and somebody has to write down what it got.

## Decision

### A tape has what an app got, and nothing that it made

There are three kinds of it, in the order in which they came:

- **Calls** of the shell: a touch, letters, a frame, a new size, an action of a screen reader. All of them go through
  one type, `ScreenApp`, and each has its time.
- **Arrivals**: what other threads and the system have for the app. They wait at a gate and are let in as the next call
  begins, so a call sees all of it or nothing. What the app makes itself, by `background` or in a database, is made
  again as the tape is played, and waits until the call that it came in. What a server or the system said is on it.
- **Facts**: what the system answers at once, by the question: the language, the clipboard, how a day is written.

The clock stands still within a call, so what reads it twice sees the same. The folder of the app is taped before the
app first reads or writes there, on whichever of its threads: its files, its database and what it kept are there again.

### Work belongs to the app that began it

Work in `background` runs on threads that all apps of a process share. It takes along what the app has in its thread
locals: the folder that stands for the disk, the system that it does as, the language and the tape. What it finds is
told in a later call than the one that it began in, so it lies at the start of the tape: files with those of the app,
answers with the number of the door of the work.

Version 1.0 had nothing of this. Work of an app that was tested or played again read and wrote in the folders of the
user, and what it asked the system was another answer each time, which nobody was told.

### Each door has a name

`GET https://…`, `pick files`, or the type of a closure. The second one of a name that opens again gets what the
second one got. `scripts/check_source.py` refuses a service that hears the system in another way, as no session would
have it.

### `aratu run` keeps each session, and `aratu replay` tells it

Each time that an app opens, a file in `target/aratu/sessions` gets what is taped as it happens, over the socket of the
tool. So it is whole when the app ends in a panic. `aratu replay` plays the last one with the code as it is now, and
says what was touched, with its line of code, what servers answered, and which words came and went after each. It
draws the app with `--pictures`, and `--at 2.5` shows one moment.

### A session is a test

`Replay::open(file, run)` answers what a `Headless` app does. `go_to` goes to a time, also back: it plays from the
start, as nothing that an app did can be undone.

With each touch goes what was touched: what it says, what is said around it, and its place in the code. Once the app
shows something else than on the tape, a finger goes where that is now. If it is not in sight, `play` fails and
says what is missing. So a session proves a repair, and goes on doing so as the app changes.

A number for all that is drawn goes with each call: places, sizes and colors, in steps of a 64th of a point. The first
call that shows something else is known by it.

### It does as on its phone

The tape says which system it is of. On a computer the app then scrolls, selects and goes back as on that system, and
has its icons and its letters. The fonts of a simulated iPhone are files of the Mac. Those of an Android phone are
brought once by the tool, and lie beside the sessions. Without them, as on another computer, letters are wider or
narrower: that is told as the first difference, and the session is played as with another version of the app.

### What nobody may read is not on it

For what is written in a `secure` field there are as many other letters. Of a `secret` there is only whether it has a
value. What JSON, a header or an address has by a name such as `token` or `password` says nothing there, also if the
JSON is a file of the app or the address is a part of an answer. What the systems keep of servers beside the files
of the app, in its cache directory, is left out as a whole: it has each address and each header as it was.

### An app that ships records if it asks for it, and pays nothing if it does not

`record_session(file)` writes one for somebody who agrees, of 32 MB at most, and `end_session()` ends it. The app sends
the file itself. All of the tape is behind one flag that only a recorder and a replay turn on. The linker sees that an
app never does, and leaves out what is behind it. A small app for Android has 8 bytes more than before, of 4,053,640,
and the same one for an iPhone none. With all services they are 4,560 and 48 bytes, of 4.8 MB.

## Alternatives Considered

- **A film of the screen**, or a picture in each second with the tree of views. It shows that something went wrong and
  nothing of why. It cannot be asked, and is no test.
- **A process recorded as a whole**, with each answer of the kernel. The program needs to know nothing of it, but
  it has to be played on a machine of the same kind, which a computer is not for a phone.
- **What changed in the state of an app**, one after the other. An app made with Aratu has no one place for its state,
  and a gesture, a list and an animation have some that no app sees.
- **A recorder that writes a test**, as those of the toolkits do. It keeps what was touched, and not what a server
  answered or what the clock said, so the test fails for other reasons than the app.
- **Arrivals as they come**, in the middle of a call. The app would have to be stopped at the same instruction again.
- **One number for all that an app asks for.** The first version had it. One question more, as by the inspector, and all
  that followed got the answers of others.
- **Going back by snapshots.** The state of an app is in closures, which cannot be copied. A session of six seconds
  is played in 8 to 20 ms, so going back is playing it again.

## Consequences

### Positive

- 80 random sessions of three apps were the same at each call as they were played: one with a server that is late or
  fails, images, threads and timers, one with live queries of a database, closed and opened again, and
  `examples/mail`. Eight of the last gave the same pixels 100 times each, side by side on a busy computer.
- So were those of `chat`, `form` and `notes` on an emulated Android phone and a simulated iPhone, played on a Mac: 62
  to 267 calls each, with the keyboard, drags and the menus of the system.
- A frame that scrolls a list takes 12.6 µs with a tape and 4.3 without one on a Mac M4, of 8,333. A touch and a
  frame are 41 bytes.
- Five faults were found by it: things that read the clock in the middle of a call, or whether a frame was already
  drawn; an app in development that ended on an iPhone as a field of several lines was focused; one with a database
  that ended as it opened in development on Android; an empty row and column of pixels around each emoji of an
  iPhone; and lists that no longer had rows past the window ready once the code was reloaded.

### Negative

- What an app finds out by itself is another one each time: `SystemTime::now()`, a random number, the order of a
  `HashMap`, a file outside of its folder. `from_outside(|| …)` puts it on the tape, and who forgets it is told
  only where the screen first differs.
- What is done before `run` is not on the tape, but for its facts.
- A thread that an app starts by `std::thread` knows of no test and of no tape, and has the folders of the user.
- Pages of the web, the preview of the camera and maps of the system are not Aratu's, and are empty as it is played.
- Files beyond the first 16 MB of a folder, the largest last, are left out in development, and beyond 8 MB in an app
  that ships. The story of the session tells of them.
- Each new door to the system needs a name, and somebody who thinks of it.

## Prior Art

- [rr](https://rr-project.org/) records a failure once, and debugs the recording as often as one wants. That a
  program does the same again if it gets the same is from there. It records what the kernel says to a process of
  Linux. Here it is what the shell says to an app, which is less and is played on another system.
- [Engineering Record And Replay For Deployability](https://arxiv.org/abs/1705.05937), O'Callahan and others, 2017: a
  recorder that people use needs no other compiler, kernel or machine.
- [Redux DevTools](https://github.com/reduxjs/redux-devtools) play the actions of an app again. An action is what an
  app makes of a touch, and this begins with the touch.
- [Session Replay for Mobile](https://docs.sentry.io/product/explore/session-replay/mobile/) of Sentry has pictures and
  the tree of views of an app that shipped. It is the film above.

## References

- `crates/aratu-ui/src/tape.rs`, `crates/aratu-ui/src/headless/replay.rs`, `crates/aratu-cli/src/sessions.rs`
- `crates/aratu-ui/src/background.rs`: what work takes along
- ADR-0073: An inspector that knows the line of each element
- ADR-0118: An agent writes an app without reading the sources
- ADR-0121: A test does what a person can
- ADR-0123: A frame is counted, and not timed
