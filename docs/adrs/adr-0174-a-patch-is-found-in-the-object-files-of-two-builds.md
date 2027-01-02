# ADR-0174: A Patch Is Found in the Object Files of Two Builds

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.3

---

## Context

An interpreter can run functions that came as data (ADR-0173). Somebody has to say which ones: too few, and the app
does something that no version of it was meant to do; too many, and all of it is slow and has to be fetched.

The sources do not tell. A compiler puts one function into another, so a changed line can be in twenty of them. The
finished program does not tell either: one instruction more moves everything after it, and each address is another one.

## Decision

**What is compared are the object files that the linker got**, of the build in the store and of the new one. There the
compiler is done, with all crates as one, and no address is decided yet: each function has its instructions, and by
name what they refer to.

**A part is the same if it does the same, and so does all that it leads to.** Its instructions and its data are equal,
and it refers to parts that are the same. Names do not count, since a compiler numbers what it makes, and does it anew
each time. Only variables and constants that somebody named are known by them: two of these are not one because they
are alike, as code can ask where they are.

**All that leads to a part that changed comes along**, up to where the app is entered. So a function of the program
never calls one of the patch by itself, nothing has to be redirected, and no variable is there twice: whoever could
reach the old one is in the patch as well. It costs little to run them as data, as what is close to the entrance runs
once for each touch or frame, and not once for each pixel.

**The way ends where the app does.** Almost every function can panic, and leads to what the standard library does then.
When that differs, all of the app would come along. The old one ends the app just as well.

**LLVM keeps functions and variables apart in such a build.** It would cut out what many functions have in common, and
put variables next to each other to reach them by one address. One more function would then change many. In a small app
for Android this costs 136 bytes.

**Everything else is that of the program**: functions and variables by the address that the linker gave them, and
constants wherever the program has the same bytes.

**Instructions that the program has are not in the patch.** Most of a function that changed is as it was, and one that
only leads to others is so as a whole. So a function is told in pieces: its new instructions, and where the program has
the others, in whichever of its functions. The linker has written addresses into those. The patch has an address only
where it has to be another one. Version 1.0 had each function as a whole.

**A patch is always for the build in the store**, and never for the patch before. A phone that missed three of them
takes one. The number that a linker gives to each build is in the patch, and another build refuses it.

**A patch says where the new build has each of its functions**, and the number of that build, which nobody gets. So a
crash is told as if that build had broken, and any tool that has its symbols knows the names. It takes about one byte
for each function, and 20 for the number.

**What cannot be right is refused as it is made**, with the name of the function: one that the system or a library
calls by itself, an instruction that the interpreter does not know, a library that the program does not have. So is a
new part that nothing is seen to lead to. A linker can put all parts of a section one after another, and code finds
them there without a name.

**A patch is proven before anybody gets it.** Finding one takes several steps, and each could be wrong where nobody
looks. So another part of the tool goes through the app as it is with the patch, from where it is entered, beside the
new build as its linker left it. Each instruction has to be the same and lead to the same, and so has each constant and
each variable that they come to. If one differs, or the patch has something that nothing leads to, there is no patch,
and the tool tells where. It is not found by the way that the patch was made, but only by the two programs and the file.

**The tests of the app come first.** The proof says that an app does with a patch what the new build does, and not
that this is right. So `aratu patch` begins with `cargo test`. In an app of `aratu new` that uses each screen by itself.

**A patch is signed**, and an app looks at the signature each time that it takes it in, not only as it arrives. So is
the list that says which patches there are. It has a time, for nobody to show an app an older one.

## Alternatives Considered

- **A difference between two finished programs**, as `bsdiff` makes it. It is small, but gives back a whole program.
  That is code, and an app may not fetch any.
- **A table that every call goes through**, so that single functions can be exchanged, as `subsecond` has it. Nobody
  who leads to a function would come along. Each call would cost more in every app, also in one that never gets a
  patch.
- **Writing the address of the new function over that of the old one**, in the tables of the program. Fewer functions
  would be data. Those pages are locked once the program is loaded, and whether an iPhone lets an app open them again
  is up to the next system.
- **Each changed function as a whole.** A correction in `aratu-ui` that is 9 KB now was 179 KB then, and the app had
  almost all of it.
- **Comparing sources**, and compiling only what changed. It would be quicker to make. It is wrong where one function
  is in another.
- **Trying a patch on a phone** before it is written, instead of a proof. It would only see what somebody taps there. It
  is still good to have it first oneself, with `--share 0`.

## Consequences

Measured with the example `mail`, and with a sample that the tests build:

- Two builds are compared in 50 ms.
- In `mail` for Android, another text changes 1 of 6,296 functions, and 9 are in the patch, which has 1 KB as it is
  fetched. One more button is 4 KB. A correction in `aratu-ui` changes 35, with 148 in the patch: 9 KB.
- The proof takes 45 ms for 12,725 parts of an app, and 0.15 s for the 53,955 of the tests of `aratu-ui`. It held for
  each of 25 pairs of builds, for Android, iOS and a Mac.
- Of 60,000 damaged copies of a patch 17,036 could still be read, and the proof refused them all. Two that it let
  through at first showed what it did not look at.
- The program of the tests of `aratu-ui` in version 0.2.0 does with a patch what those of this version ask for: 1,869
  tests pass, and none fails. The patch has 10,203 functions, as another version of a crate has other names in it. Each
  version is checked in this way against the last one (`scripts/as_data.py --from`).
- The sample with other functions, types, tables, closures, variables, values of threads and parts of the standard
  library that it never had shows the same with a patch as when it is built anew, on a Mac and on Android 17.
- It needs a build with all crates as one (`lto = "fat"`, one unit), as `aratu new` sets it, and the same compiler as
  the build in the store. Another compiler changes everything.
- The object files of a build in the store have to be kept.
- New values of threads work on Apple and Android. Linux has no room for them in a program that runs.

## Prior Art

- [Ksplice](https://www.ksplice.com/doc/ksplice.pdf) by Arnold and Kaashoek corrected a running kernel in 2009: it
  "identifies the code modified by applying a patch by comparing the kernel's binary code before applying a patch (pre)
  with the kernel's binary code after applying the patch (post)", since these differences "already express what we
  actually care about". From here comes that object files are compared, with every function in a section of its own. It
  puts a jump into the old function, which an app cannot do.
- [Courgette](https://www.chromium.org/developers/design-documents/software-updates-courgette/) of Chromium makes
  updates small, although "even a small source code change causes a disproportional number of byte level changes": it
  "uses a primitive disassembler to find the internal pointers" and leaves them out of the comparison. From here comes
  that instructions are compared without their addresses. It makes a whole program of that again, which here nobody may.
- [kpatch](https://github.com/dynup/kpatch) does the same with `create-diff-object`. Of variables it says that "patches
  which modify statically allocated data are not directly supported". Here they are, since all that leads to one comes
  along.
- [`subsecond`](https://docs.rs/subsecond/latest/subsecond/) has "diffing of object files for function invalidation"
  for programs in Rust, as they are developed.
- [Shorebird](https://docs.shorebird.dev/code-push/faq/) makes each patch from the release in the store, and an app
  takes it at its next start.

- [Alive2](https://github.com/AliveToolkit/alive2) looks at what LLVM made of a program, each time that it makes
  something, and not at LLVM: its plugin "tries to validate every IR-level transformation performed by LLVM". From here
  comes that each patch is proven, and not the part of the tool that finds it.

## References

- [ADR-0173](adr-0173-what-changed-in-an-app-comes-as-data.md), what runs them
- `crates/aratu-patch/src/make/compare.rs`, `crates/aratu-patch/src/make/words.rs`,
  `crates/aratu-patch/src/make/linked.rs`, `crates/aratu-patch/src/make/pack.rs`,
  `crates/aratu-patch/src/make/proof.rs`, `crates/aratu-patch/src/tests.rs`
