# ADR-0166: Checks by What a Change Reaches, and Versions from a Branch

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

A pull request spent most of its time waiting for a Mac. GitHub gives an organization on the free plan five of them at
a time, and each pull request asked for six. A job that gets none within 15 minutes ends, and began again at the end of
the queue. Of the last eight that passed, seven needed more than one attempt. The median was 43 minutes until all was
green and the longest 93, where the slowest job works for 10 (#24).

Each merge into `develop` made a beta (ADR-0150). If the pull request had not all of the branch in it, that asked
for six more, and one to build the tool. On 30 December nine runs waited for five Macs, and among them was version
0.1.2.

There are many machines with Linux, and none of their jobs ever lost its turn.

## Decision

### A script tells what a change can reach

`scripts/plan.py` finds the crate of each file, and the crates that are built with it: by their dependencies, by the
features that an app names, and by the system. Folders called `apple`, `uikit` or `android` are of one system. Tests
and `Headless`, which they run in, are in no app. What it does not know, and what decides how everything is built, is
checked for all.

| Changed | Macs | Counted |
| --- | ---: | --- |
| docs | 0 | nothing |
| Java, or a module of Android | 0 | the size of an app for Android |
| the layout, the text, the elements | 1 | all screens, and the size for Android |
| charts | 1 | the screens with a chart |
| a module of Apple | 2 | the size of an app for iPhones |

The costs are asked in the same way: only screens that the change can make dearer are counted. That of an iPhone
takes a Mac, so into `develop` it is weighed only for what it alone has. The rest is seen in the app for Android.

### The tests run on Linux, and those about an iPhone on a Mac

They had a Mac because their texts have the width of its font. With the fonts of Ubuntu, 9 of some 2,300 tests of
the interface and the examples still fail. They say so (`ignore = "it is about the fonts of an iPhone"`), and run
on a Mac. The machines are ARM, as the phones are. The tests of `aratu-text` are about the letters of a Mac, and stay
beside those of the pixels.

A driver of Vulkan that needs no GPU is there too. So the backend for Android draws its cases in the CI, which were
only tried by hand before.

### A branch gathers a version, and is checked for everything

`release/v0.1.3` is made of `develop`. Each push into it is checked in full, with all the costs against `main` and
the tests on a Mac as well, and makes a beta. It goes into `main` as it is, and nothing is checked twice. What is
merged into `develop` makes no version any more. It is checked again on Linux alone, as two changes that are fine by
themselves may not be so together.

The number is still that of the commits. `scripts/release.py branch` tells the name of the branch, and one whose
commits ask for another number fails.

`main` asks for a check that only such a branch has, `Checked in full`. A pull request from anywhere else never gets
it, so nothing gets into `main` that was checked in part.

### The pull request is told what became dearer

A bot writes one comment, with only the screens and sizes that went past the limits of ADR-0155, and writes it anew
after each push. If nothing is dearer it writes none.

### Crates are renewed once a week

Dependabot opens one pull request for all the small steps together, and one for each new major version. It waits for a
week after a crate was published, but not for a correction of security. They are checked and counted as any other.

## Alternatives Considered

- **More Macs**, by a paid plan. It is the same waiting with a larger number, and tests of a layout need none.
- **Paths in the workflow** (`paths:`), as many projects have them. A list of folders for each job says what
  `Cargo.toml` says already, and is wrong once a crate begins to use another. GitHub also leaves a required check
  waiting for ever if its workflow was skipped by them.
- **`determinator`**, which finds the changed crates by the graph of cargo. It compares the full graph of two commits,
  and is a program to compile first. It knows nothing of modules of one system, which decide here whether a Mac is
  needed.
- **A merge queue.** It checks several pull requests at once before they go in. It is for many people who merge on the
  same day, and each group would ask for the Macs again.
- **`develop` into `main`**, as before. Work on the next version would go into the one that is being tried.
- **A beta each day from `develop`.** Nobody would say what it is for, and it takes four Macs also when nobody tries it.

## Consequences

### Positive

- A pull request asks for one Mac or none, and at most for two, where it asked for six.
- The 428 cases of the backend for Vulkan run for each change that can reach them.

### Negative

- **What breaks only on a Mac is found later**, when the version is gathered: the apps for Apple, the nine tests about
  its fonts, and the size for iPhones by code that Android has too.
- **A name of a folder says what is of one system.** A module for Apple that is called otherwise is checked for all,
  which is only slower. One for all that is called `apple` would be checked too little.
- **A correction in `release/*` has to go into `develop` too**, by a pull request of that branch.
- Whoever waits for something new waits for a branch, and no longer has it an hour after the merge.

## Prior Art

- GitHub, [Limits of Actions](https://docs.github.com/en/actions/reference/limits): five jobs on macOS at a time, for all
  repositories of an organization together.
- GitHub, [Troubleshooting required status
  checks](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/collaborating-on-repositories-with-code-quality-features/troubleshooting-required-status-checks):
  why the one check that is asked for is a job that always runs.
- [`determinator`](https://docs.rs/determinator/latest/determinator/), which "decides, given a proposed change, which
  packages may have had changes". What a change reaches is found in the same way here, and by system.
- Trunk Based Development, [Branch for release](https://trunkbaseddevelopment.com/branch-for-release/): a branch that is
  made just before a version, and gets no more than corrections.
- The compiler of Rust, [Performance testing](https://rustc-dev-guide.rust-lang.org/tests/perf.html): a bot that writes
  into a pull request what became slower. There most are asked for by a person, and here each is counted.
- GitHub, [Options of Dependabot](https://docs.github.com/en/code-security/reference/supply-chain-security/dependabot-options-reference):
  groups, and the days that a new version has to wait.

## References

- [ADR-0150](adr-0150-versions-are-made-by-merging.md), [ADR-0155](adr-0155-a-frame-that-became-dearer-fails.md)
- `scripts/plan.py`, `.github/workflows/check.yml`, `.github/workflows/release.yml`, `.github/dependabot.yml`,
  `docs/contributing/releases.md`
