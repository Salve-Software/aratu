# ADR-0125: What a new app compiles

**Status:** Accepted
**Date:** 2026-12-27
**Version:** 1.2, for the folders of Rust 1.100

---

## Context

Whoever writes an app waits for the compiler. The first `cargo test` of a project that `aratu new` made
took 66 s on an M4 at rest, and the roadmap asks for 30. After that
each change of the app takes a second or two, a hundred times a day.

The first build was 2,532 billion instructions of `rustc`
(`docs/benchmarks/2026-12-27-first-build.md`):

| | Billion instructions |
| --- | ---: |
| Crates that only run in the compiler: macros, `naga`, build scripts | 992 |
| The crates of Aratu | 852 |
| `read-fonts` and `harfrust` | 297 |
| The bindings of Apple's systems | 260 |
| Other crates | 115 |
| The app | 17 |

Most of the first line was optimization, for code that runs for some milliseconds. The project had
`opt-level = 3` for `[profile.dev.package."*"]`, which are all crates but the app. Cargo puts it
above its own rule that macros and build scripts are not optimized, and above `build-override`.
`syn` took ten times as long as it does otherwise.

And the longest path went through them: `syn`, a macro, `half` and `naga`, the build script of
`aratu-metal` that needs it, and only then the crates of Aratu, one after another.

## Decision

**The profile of a new project names the app, and not the rest.** `[profile.dev]` optimizes, and the
table `[profile.dev.package.<app>]` does not. What only runs in the compiler then goes by the rule
of cargo and is not optimized either. The workspace of Aratu, with 59 crates of its own, names the
eleven dearest macros at level 0 instead.

**The app is made in 64 parts, and not in 256.** Those are what cargo takes for a crate that
changes. Each part is a file that is copied and linked again: an app with 800 lines builds in 1.08 s
after a change, and took 1.35, and one with 4,600 lines in 1.80 and took 2.06.

**The crates of Aratu are not built for a change of theirs.** `incremental = false` holds for all
but the app. Cargo does so by itself for crates of crates.io, and not for those of a folder, where
it cost 10 to 20%.

**Of the bindings of Apple's systems an app gets what Aratu calls.** The root `Cargo.toml` names the
features, one list for each binding. All of them were on: 177 of Foundation, of which Aratu names
25.

**`cargo test` makes one program.** The template says that `main.rs` and the comments have no tests.
Without that cargo builds the library a second time, links it to an empty test, and asks `rustdoc`.

**A new project begins with the crates that the last one built.** `aratu new` keeps a list of the
projects that it made, in `~/.cargo/aratu/projects`. It copies the crates of the latest one that has
the same framework and is not being built, with its `Cargo.lock`. The last app stays behind, and so
do the crates in its folder: cargo tells two of one name apart only by their dates, and the next app
could get the code of the last. A lock that is there already is left alone. The file system of macOS
copies without taking room. Cargo looks at each crate as at its own, and builds again what does not
fit.

**A test counts the crates of a new app** for each system, so that another one is a decision.

## Alternatives Considered

- **`opt-level` 1 or 2 for the framework.** It is what one tries first, and it saves little: of the
  31 billion instructions for `aratu-vector`, 30 are left at level 2, 26 at level 1 and 27 at `s`.
  Only level 0 is cheap, at 7. With it an app in development takes 9 to 12 times the instructions,
  and to open a message in an inbox would take longer than a frame.
- **`lto = "off"`.** Cargo's `lto = false` still has the link-time optimizer go over the sixteen
  parts of each crate. Without that the first build takes 325 billion instructions less. But the
  longest path hardly gets shorter, by 2 s on ten cores, and the app in development takes 1.3 to 1.7
  times the instructions to open a screen or to draw one. The first build is there once, and the
  frames and tests all day.
- **`"*"` as it was, and level 0 for `syn` and each macro by its name.** Ten names that nobody who
  writes an app knows. They change with the versions, and cargo warns of one that is gone.
- **`[profile.dev.build-override]`**, which is made for macros and build scripts. The table `"*"` is
  put above it, so it did nothing.
- **One target folder for all projects**, or a shared `build.build-dir`. Cargo names the crates of a
  project by their place in it. Two projects called `notes` have the same names there, and cargo
  takes the crate of one for that of the other if the dates of the files allow it. Their builds
  would also wait for each other.
- **`sccache`** keeps crates for all projects. It is one more program to install, and it does not
  keep macros nor what is linked.
- **Crates that are built already**, as Flutter and React Native bring them. A library in Rust fits
  one version of the compiler. `serde_derive` once came as a program that was built already, and the
  community refused it.
- **The traits of `serde` from `serde_core`**, so that no crate of Aratu waits for the macros.
  Written and taken out again: by the graph it brings nothing, for the longest path is another, and
  each app has the macros anyway.
- **`hint-mostly-unused`, a compiler with several threads or Cranelift.** They need the nightly
  compiler. The first would suit `read-fonts`, of which an app uses a small part.
- **No more `cargo check` in `AGENTS.md`**, for it goes through all crates once more, 212 billion
  instructions. But then each look at a change would cost three times as much.
- **Debug information for lines alone** in the app. A change of an app with 800 lines would build in
  0.91 s in place of 1.08, and a debugger would show no variables.

## Consequences

The first `cargo test` of a new project takes 1,466 billion instructions in place of 2,532, and 414
s of the processor in place of 705 on a busy M4. By the graph of the crates ten cores need 27 s and
needed 50. By the clock it is 77 s in place of 128, with a browser that takes three of the ten, so
the first project of all misses the 30 s that the roadmap asks for. The next ones compile the app
alone, in 4 s.

After a change, `cargo test` takes 1.3 s of the processor in place of 3.4 for an app of 800 lines,
and 1.2 in place of 2.7 for the starter.

An app in development runs as before: opening an inbox of 1,000 rows, dragging it, opening a
message, typing and drawing a whole screen take the same instructions, by 3%.

- 127 of the 1,466 billion instructions, and 36 s of the processor, were `naga` and all that only it
  needs, for the shaders. ADR-0060, version 1.1, has them translated before, so that 1,339 are left.
- Whoever calls another part of a system of Apple names it in the root `Cargo.toml`. The compiler
  says that it is missing, and seldom that a feature would bring it.
- An app that is split into crates has to name each in its profile, or they are optimized and build
  slowly after a change. The template says so. So does cargo if the app gets another name.
- Tests in `main.rs` and examples in comments are not run. The template says so, and two lines bring
  them back.
- A new project begins with the versions of the last one, as its lock comes along. `cargo update`
  brings newer ones.
- On a file system that cannot share what is copied, a new project takes some hundred megabytes at
  once, which it would have built.
- How cargo lays out what it built is promised by nobody, and it changed in Rust 1.100: a folder for
  each unit, and another lock while something is built. Both ways are known. The CI runs all tests
  with the newest Rust too, where the next change shows.
- What is left is on one path: `read-fonts`, `harfrust`, `aratu-text` and `aratu-ui` wait for each
  other, 25 of the 27 s. Of `read-fonts` that is 8 s for types alone, before any code. If `aratu-ui`
  did not wait for the crates that shape text, ten cores would need 24 s. By the clock it waits for
  them alone for 18 of the 77 s.

## References

- ADR-0060 (shaders), ADR-0067 (reloading), ADR-0118 (agents)
- `docs/benchmarks/2026-12-27-first-build.md`, phase 16 of `docs/ROADMAP.md`
- `crates/aratu-cli/templates/project/Cargo.toml.txt`, `crates/aratu-cli/src/built.rs`,
  `crates/aratu-cli/src/new.rs`
- [Profiles](https://doc.rust-lang.org/cargo/reference/profiles.html) in the book of cargo
