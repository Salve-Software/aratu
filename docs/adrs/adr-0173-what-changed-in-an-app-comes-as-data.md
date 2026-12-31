# ADR-0173: What Changed in an App Comes as Data, and an Interpreter Runs It

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.3

---

## Context

An error in an app that is out takes days to correct: the app is built again, waits for the review of a store, and then
for each user to take the update. Apps in JavaScript have another way. Their code is text, so they fetch another text.
An app of Aratu is instructions of the processor, and no store lets an app fetch those:

- Apple: "an Application may not download or install executable code", but "interpreted code may be downloaded", as long
  as it does not change what the app is for, does not get around the signing of code, and opens no store of its own.
- Google Play: an app "may not download executable code (such as dex, JAR, .so files)", which "does not apply to code
  that runs in a virtual machine or an interpreter".

On an iPhone the system sees to it, too: a page of memory that the app has written never becomes code.

## Decision

**Only the functions that changed are fetched, as data, and an interpreter runs them.** All others stay the code that
the store has given out, and run on the processor. `aratu-interpreter` runs what a compiler wrote for ARM64, as it is:
the processor of every phone that Aratu supports. So an app has nothing to do for it, and any function of Rust can
change, in the app, in a crate and in Aratu itself.

**An instruction becomes an operation once**: a function of the interpreter with the registers and the number that it
needs. What never changes for an instruction is part of that function, such as the condition of a jump, the kind of a
shift or how it comes to an address, so it is not asked for each time (version 1.3).

**Each operation goes to the next one itself**, and not back to a loop that would call it (version 1.3). The compiler
makes a jump of a call that comes last in a function, so nothing stays on the stack. Rust promises that to nobody. So
a loop calls them as before below the second level of optimization, after each jump back, and after the few operations
that need memory of their own. A test looks at the code of all others in an optimized build, for one that comes back.

**Both kinds call each other as they are used to.** A function that came as data runs on the stack of its thread, with
the registers where the program expects them, and the interpreter keeps its own state elsewhere. For whoever calls one
from outside, as through a table of methods, 4,096 entries are in the program from the start. Each tells the interpreter
where it was entered. No memory is made executable, and no page of the program is written to.

**The calls of a thread can be told, those of both kinds.** A function for ARM64 that calls another one keeps two
numbers on the stack: where its caller keeps the same two, and where it goes back to. One that came as data keeps them
too, as its instructions say, and what it goes back to is an operation. So the calls are read there one after another,
and each operation is one of a function and of an instruction in it. The unwinder of a system stops at the first.

**The processor does the arithmetic of vectors and floats itself.** Each of these instructions is in the interpreter
once, with registers of its own, so a result has the same bits. Those with a number in them are too many for that, and
are done one lane at a time.

**What is not known is refused**, before anything runs. The tests give each instruction of their own program, and each
one for vectors that the assembler knows, to the processor and to the interpreter, with the same registers. And
`scripts/as_data.py` runs the tests of other crates with every one of their functions as data.

## Alternatives Considered

- **Screens as data**, drawn by the elements that an app has. No store minds it. It corrects no error in the code, and
  an app would have to be written for it.
- **All of the app as WebAssembly.** It would be interpreted on an iPhone even where nothing changed, and each function
  of Aratu, of a system and of a crate in C would need a way in. Most crates that apps use could not come along.
- **JavaScript for what may change.** It is another language, for the parts of which one would have to know beforehand
  that they are wrong.
- **An own code for the interpreter**, made by a compiler of ours. It could be quicker. The code for the processor needs
  no second compiler, and fits the memory that the program has.
- **Instructions for vectors done in Rust.** There are more than a thousand, and each would have to round, saturate and
  treat what is no number as the processor does.
- **One operation for two instructions that often follow each other**, as a comparison and the jump after it. That was
  tried, and made functions 1 to 5 % quicker. It is the most frequent pair of all, 6 of a hundred in the tests of lists,
  and no other comes to 2. Each would be one more way in which an instruction can be read.

## Consequences

All of the 1,871 tests of `aratu-ui` that end do so with each of its 15,773 functions as data, too, in 42 s instead of
30, and in 55 before version 1.3. The other 57 panic by themselves.

Measured on an M4 with the example `mail`, built as for a store, with all of its code optimized as one:

- The same source gives the same code, byte by byte. A small correction changes 5 of 4,193 functions, a new button with
  what it does 5, and a correction in `aratu-ui` 35. With all that lead to them these are 16, 11 and 166.
- With the correction in `aratu-ui` as data, a frame of a list that is dragged takes 0.02 ms longer.
- A function as data takes 4 to 22 times as long as on the processor: 0.7 to 1.1 ns for each instruction, and 2.3 for
  each of those on floats. A loop over all pixels of an image should not come this way. The table has what version 1.3
  changed, as medians of 9 runs of both that took turns (`time_functions_as_data`). An emulator of Android has the same.
- An operation has 24 bytes, so 100 KB of code take 600 KB of memory once all of it has run. A function is only read as
  it is called for the first time.
- An app without it has nothing of it. The interpreter takes 124 KB of one that has it.

| In µs | On the processor | Version 1.2 | Version 1.3 |
| --- | ---: | ---: | ---: |
| 100,000 random numbers | 154 | 1,260 | 678 |
| 2,000 numbers sorted | 12.4 | 298 | 147 |
| The places of 400 children in rows | 4.4 | 84.1 | 54.5 |
| 200 lines of text, written, sorted and read | 97.1 | 662 | 483 |
| 3,000 entries of two maps | 75.8 | 1,561 | 1,215 |
| Floats and their sines | 1.9 | 43.8 | 37.5 |
| A function that calls itself | 2.0 | 63.0 | 44.3 |
| A call from the program, in ns | 0.8 | 24.9 | 12.8 |

What cannot come this way: Java, Swift, permissions, and libraries that are not in the app. An app has to end at a
panic, as it does by the settings of a new project: nothing unwinds through the interpreter.

An app that was built for another processor, as for an emulator on a computer of Intel, takes no such functions.

Nobody but Apple can say what it takes for interpreted. No app with this has been through its review yet.

## Prior Art

- [Shorebird](https://docs.shorebird.dev/code-push/faq/) does the same for Flutter: "a patch's changed code runs in
  Shorebird's interpreter". From here comes that all that did not change stays with the processor, which
  [its authors measure](https://shorebird.dev/blog/shorebirds-ongoing-performance-work) as a share of each patch. They
  [wrote an interpreter](https://shorebird.dev/blog/how-we-built-code-push/) for the code of Dart. Here it is that of
  the processor, so it does not matter which language it was written in.
- [Python 3.14](https://docs.python.org/3/whatsnew/3.14.html#whatsnew314-tail-call-interpreter) has an interpreter
  that "uses tail calls between small C functions that implement individual Python opcodes, rather than one large C
  `case` statement". A [parser of
  Protobuf](https://blog.reverberate.org/2021/04/21/musttail-efficient-interpreters.html) did so before, and tells why
  nobody should count on it without a promise of the compiler: "this is best-effort, not something you can rely on".
  From here come the operations that go on by themselves, and the loop for where they do not.
- [`subsecond`](https://docs.rs/subsecond/) of Dioxus replaces single functions of a program in Rust as it is developed,
  through a table that each call looks at. It needs memory that becomes code.

- [The rules for calls on ARM64](https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst) say that
  "conforming code shall construct a linked list of stack-frames". From here comes how the calls are found.

## References

- [Apple Developer Program License Agreement](https://developer.apple.com/support/terms/apple-developer-program-license-agreement/),
  3.3.1 (B), and [Device and Network Abuse](https://support.google.com/googleplay/android-developer/answer/9888379?hl=en)
  of Google Play, both as of 2026-12-31
- Arm Architecture Reference Manual for A-profile, DDI 0487: chapter C4, how instructions are written
- [ADR-0067](adr-0067-reloading-the-app-as-a-dynamic-library.md), what happens in development
- `crates/aratu-interpreter/src/program.rs`, `crates/aratu-interpreter/src/bridge.rs`,
  `crates/aratu-interpreter/src/tests/`
