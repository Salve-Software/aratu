# Contributing to Aratu

Aratu is an early prototype. Its API still changes, and [the roadmap](docs/ROADMAP.md) lists what is
missing. Problems, questions and patches are welcome.

## Before a large change

Open an issue first, and say what you want to do and why. A change that chooses between approaches
needs a decision record in [`docs/adrs/`](docs/adrs), and it is quicker to agree on that before the
code is written.

## Building and checking

You need stable Rust, 1.95 or newer. The Android SDK and NDK, and Xcode, are only needed for the
phones.

```sh
cargo run --release -p mail      # an example in a window
cargo test --workspace           # the tests, most of them without a window
sh scripts/check.sh              # everything: format, structure, lints on each platform, tests
sh scripts/check.sh --lint       # everything but the tests
git config core.hooksPath .githooks   # refuses a commit that the first checks would refuse
```

`scripts/check.sh` has to pass before a change goes in. The tests that drive an app on a simulator
or an emulator are in [`docs/contributing/tests.md`](docs/contributing/tests.md).

## How the code is written

| | |
| --- | --- |
| [`architecture.md`](docs/contributing/architecture.md) | the crates, what depends on what, and what always holds |
| [`rust.md`](docs/contributing/rust.md) | Rust as it is written here |
| [`structure.md`](docs/contributing/structure.md) | how large files, functions and structs may be |
| [`comments.md`](docs/contributing/comments.md) | few comments, and what they are for |
| [`lint.md`](docs/contributing/lint.md) | the checks, and how a lint is left out |
| [`tests.md`](docs/contributing/tests.md) | where tests live, and how they are named |
| [`performance.md`](docs/contributing/performance.md) | 8.33 ms for a frame, and no claim without a number |
| [`adr.md`](docs/contributing/adr.md) | when and how a decision is recorded |
| [`releases.md`](docs/contributing/releases.md) | how a version is made, and what a commit has to say for it |

## Commits and pull requests

- Pull requests go into `develop`. `main` has the last version. The checks are those that a change can need, and a
  comment tells what it made dearer.
- [Conventional Commits](https://www.conventionalcommits.org): `fix(text): keep the caret on its line`.
  The subject has at most 50 characters, and the body says why. The next version is found by them: a `!`, as
  in `feat(ui)!: name the time zone`, says that apps have to change something.
- One subject for each commit. Each of them compiles and passes the tests of the crates it changes.
- A bug fix begins with the test that fails.
- What runs in every frame comes with its numbers before and after. A change that makes a frame
  dearer says why it has to.
- Everything is in English.

## Tools

Aratu is developed with the help of coding assistants, and you may use them too. The rules are the
same for all code: whoever opens a pull request has read and understood it, has run the checks, and
answers for it.

## Reporting a problem

Say which version of Aratu and of the system you use, what you did, what you expected and what came
instead. The smallest code that shows it helps most: a test with `Headless` is the best report, as it
runs on any computer.
