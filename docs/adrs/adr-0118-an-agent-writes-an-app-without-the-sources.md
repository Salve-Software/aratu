# ADR-0118: An agent writes an app without reading the sources

**Status:** Accepted
**Date:** 2026-12-26, amended 2026-12-31
**Version:** 1.3

---

## Context

Many apps are written with a coding agent today. The compiler of Rust tells it what it did wrong,
which is a good start. But no model knows a new framework from its training.

To see what that costs, three models got a new project of `aratu new`, the crates as crates.io would
have them, and a request for a small app (`docs/benchmarks/2026-12-26-agents.md`). All three
finished it, and hardly ever used a function that does not exist. What cost them was reading: 2.5 to
8 minutes of it before the first line of code, and up to 557,000 tokens in all. They had to find out
by themselves that there are components, that these are a feature which is off, that `saved` is not
a disk, and how an app is tested.

## Decision

**The tool has the documentation, and prints the part that is asked for.** `aratu docs` lists the
topics with their sizes, `aratu docs lists` prints one, and any other word finds the lines with it.
There is the guide, the whole code of the app that the guide builds, and every public function by
topic. It is text of the version that is installed, for any agent that can run a command, and for
people. A topic begins with what to know first, which `docs/TOPICS.md` has (version 1.1).

**There is code to begin from** (version 1.1). `aratu docs rows` prints a small screen that is like
what one has to make, and `aratu docs dialog` a control with all that it can do. They are the files
of `examples/samples` and of the gallery, which are built and tested, so what is printed works.

**A name of another kit leads to the one here** (version 1.1). `aratu docs VStack` finds it in
`docs/NAMES.md`, for SwiftUI, Compose, Flutter, React Native and the web. A method that the compiler
has no good proposal for, as `on_click` or `border_radius`, exists under that name only to be an
error that says which one to write.

**An error has the way out in it** (version 1.2). A small model got 52 screens with one mistake each, of
somebody who knows another kit, and only what the compiler says of them. With one change for each it
repaired 40. What it did not know was a name most of the time. So components have such methods too,
`Color` is a deprecated name whose note says what to write, and what a property takes names what is
ready-made. Where the compiler proposed something wrong that compiles, as `300.0` seconds, the argument
has a trait of its own with a message (ADR-0107). Two new agents then repaired 49 of 51.

**`use aratu::prelude::*;` is the first line of each file** (version 1.1). A list of imports was
looked up and mended for each control.

**`docs/API.md` is made from the sources**, by `scripts/list_api.py`: one line for each function,
with its signature and the first words of its documentation. A type that takes a value, a signal or
a closure is written `~f32`, which is said once at the top. The check of the repository fails if the
file is old, or if something public is in no topic. A type has its traits at the end of its line, as
`Copy + Ord + Hash + Serialize`, and a function what it asks of a value, as `toast<T: Into<Toast> +
Clone + PartialEq>` (version 1.3). Three of five agents had gone into the sources for the `derive` of a
type: whether a day can be kept, compared and put into a set.

**A new project has an `AGENTS.md`** of 50 lines: what to read first, what is where, how to know
that the app works, and what goes wrong most often. It goes into the context of every task, so it
has only what is needed in most.

**What `aratu new` writes is an example of the repository**, `examples/starter`, which is built,
linted and tested with the others. It uses the components and keeps a value on the disk, so that
nobody has to find out that these exist.

**A test has a phone, and not a view.** `Headless::launch(run)` opens the app by the function that
opens its window otherwise, with its colors, the bars of a phone and an empty disk. `relaunch(run)`
closes it as a phone does and opens it again. `save_picture` writes what is on the screen, which an
agent can look at. It compiles and runs in about a second, without a simulator.

**What goes wrong is made right in the framework before it is explained.** The screens of a stack
have a color of their own now, and a change to a signal of a closed screen does nothing (ADR-0006),
where there could have been two more lines in `AGENTS.md`. Since then a `page` keeps clear of the
notch and of the keyboard, `list_of` gives each row its item, a `form` tells what is wrong and goes
there, and a value that is read once though it changes is told with its line (version 1.1).

**Each change is measured with new agents** and the same request, by `bench/agents`.

## Alternatives Considered

- **A server of the Model Context Protocol with the documentation.** Each agent has to be told to
  use it, each in its own way, and it does what a command does.
- **A skill or a plugin.** It works in one agent.
- **A page on the web, as `llms.txt`.** It is of one version, which is not the one that is
  installed, and an agent that may not use the network has none.
- **All of it in `AGENTS.md`.** The functions alone are 90 KB, about 25,000 tokens in every task,
  also in one that changes a color.
- **What `cargo doc` writes.** It is HTML, in thousands of files. The agents read the sources
  instead.
- **`#[doc(alias)]` for the names of others.** It is what the language has for that, but the
  compiler proposes such a name only inside of the crate that it builds, and never to an app.
- **Names as in other frameworks**, so that what a model guesses is right. There is not one to
  follow: SwiftUI, Compose, Flutter and CSS each have their own. Guesses were rare, and the compiler
  names the nearest function. Where they agree, as in `SpaceBetween`, theirs is taken (version 1.2).

## Consequences

The same request with the documentation: 4.2 and 4.6 minutes in place of 18.2 and 9.3, with the
first code after 1.6 and 2.1 minutes. Neither agent had to read the framework to find a function.
With the pages, the forms and the samples of version 1.1, the same app takes 24 to 38% less lines
and 14 compilations in place of 51 and 29.

- The tool includes files from outside of its folder, `docs/` and `examples/`. `cargo package` does
  not take them: they have to be copied into the crate before it is published.
- `aratu docs` tells of the version of the tool, which may not be that of the project. Both come
  from one release, and nothing checks it yet.
- Everything public needs a topic, and a first sentence that says enough by itself. What is added
  has to be named in two more files, `scripts/list_api.py` and `docs/NAMES.md`, and only the first
  of them is checked.
- The prelude has some 250 names. A function of the app that is called like one of them hides
  it without a word, as that is what the language does.
- What is measured depends on the models, which change, and on chance: minutes of difference between
  two runs say nothing.

## Prior Art

- [AGENTS.md](https://agents.md), the name that most agents look for, and
  [llms.txt](https://llmstxt.org/), one of the alternatives above.

## References

- ADR-0006 (signals), ADR-0070 (components)
- `docs/benchmarks/2026-12-26-agents.md`, `docs/benchmarks/2026-12-27-mistakes.md`,
  `bench/agents/README.md`
