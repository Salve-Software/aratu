# ADR-0150: Versions are made by merging

**Status:** Accepted
**Date:** 2026-12-28
**Version:** 1.1

---

## Context

There was a policy of versions (`docs/VERSIONS.md`) and no version. An app could only take the code of the day.

- The 41 crates of the framework depend on each other, and an app only names one of them, `aratu`. The tool has
  to fit the framework, as it reads what an app says to it.
- Many small commits go in each day. A person who has to choose a number and write down what is new for each
  of them stops doing it.
- Below 1.0 the numbers of [Semantic Versioning](https://semver.org) promise nothing. Cargo reads them
  otherwise: it takes `0.1.9` for `0.1.0` by itself, and never `0.2.0`.
- Who tries what is new wants it on the same day. Who has an app in a store wants it once it was tried.

## Decision

**A merge into `main` makes a version.** A beta is `0.2.0-beta.3`, the third try of what will be `0.2.0`. Until version
1.1 of this decision each merge into `develop` made one, and `develop` was merged into `main`. Now both come from a
branch that gathers a version ([ADR-0166](adr-0166-checks-by-what-a-change-reaches.md)).

**The commits say which number goes up.** They follow Conventional Commits already. While there is no 1.0, a
`!` raises the second number, and a `feat`, `fix` or `perf` the third, as cargo means them. Docs, tests and code
that does the same in another way make no version.

**What a commit does not say is found.** `docs/API.md` has each public function with its types, made from the
sources. It is compared with that of the last version. If something is gone or takes other types and no commit
has a `!`, the checks fail and name it. To take a signal too, where a value was taken, is no such change.

**All packages have one version**, and the tool has the same.

**The number is only in the commit of the tag.** That commit is made of the one that was merged, and is in no
branch. In a branch the version is always `0.0.0-dev`. So nothing writes into `main` or `develop` but people, and
the two never differ by a number. What a beta has to have is worked out from the commits: if the last version has
a correction that `develop` does not, no beta is made until it is merged.

**A version is a page on GitHub** with what an app has to change, what is new, what is faster and what was
corrected, and the tool for five kinds of computers. `scripts/install.sh` takes it from there. An app names the
tag, which `aratu new` writes.

`scripts/release.py` works all of that out, and can be asked at any time. `.github/workflows/release.yml` does it,
after all the checks have passed on what was merged. They have already if the pull request had all of the branch in
it, as the files are the very same. Otherwise they run again.

## Alternatives Considered

- **semantic-release.** It has branches for betas, and finds a version by the commits. It leaves versions below
  1.0 out on purpose, and begins at `1.0.0`. It is a program for Node with a plugin for each step, and for cargo it
  has to write the number into the branch.
- **release-plz**, which many Rust projects have. It keeps a pull request open with the next version, for
  crates on crates.io or for tags. Nothing in its settings makes betas from another branch.
- **A file for each change**, as covector has it for Tauri. It says more than a commit can. It is one more
  thing to write, beside commits that say it already.
- **A pull request that has to be merged for each version.** `develop` is that already: it waits until somebody
  merges it.
- **A version for each package.** Tauri has that. An app would have to know which ones go together.
- **The next number in the branch, with `-dev`**, as Bevy has it. Then a robot writes into `main` after each
  version, or somebody forgets it.
- **`cargo semver-checks`**, which the policy named. It compiles the documentation of both versions, and what
  matters here is a list that exists.
- **crates.io**, now. A name there is for good, and the packages change too much. A tag of git does the same for
  an app. It is left for later, and the same steps can publish there.

## Consequences

- **Whoever writes a commit decides what apps are told.** A default that changes, or an older iOS that is no longer
  supported, is in no list of functions. The review of a pull request has to ask.
- **An enum or a struct with one more part counts as a change that breaks apps**, as it does for cargo. A body
  that says `Compatible: yes` is for the cases in which it does not.
- **`develop` has to go into `main` by a merge commit.** One that is squashed says only what its title says.
- **A beta is there some time after the merge.** The tool has to be built for five kinds of computers. If the pull
  request lacked something of the branch, the checks run again before that: less than ten minutes, and longer
  when GitHub has no Mac free. Merges that come meanwhile share the next one.
- **An app downloads the whole repository once** for each computer, 25 MB, as cargo does for a tag of git.
- Tried on a clone, with the steps of the workflow: a first version, two betas, one that breaks apps, the version of
  them, a correction of it, and the beta that was refused until it had that too. An app that the tool of such a
  version made was built from its tag.

## Prior Art

- [Zed](https://github.com/zed-industries/zed/blob/main/.github/workflows/bump_zed_version.yml): a preview for who
  wants it now, which becomes the stable version. It does that once a week, with a branch for each version. Here
  somebody decides when, by merging.
- [Bevy](https://github.com/bevyengine/bevy/blob/main/.github/workflows/post-release.yml): `-dev` in the main
  branch between two versions.
- [egui](https://github.com/emilk/egui/blob/main/RELEASES.md): all crates with the same number, also those that did
  not change.
- [Dioxus](https://github.com/DioxusLabs/dioxus/blob/main/.github/workflows/publish.yml): the tool for each kind of
  computer on the page of a version, built from its tag, and one channel for what comes and one for what is out.
- [semantic-release](https://semantic-release.gitbook.io/semantic-release/recipes/release-workflow/pre-releases): a
  branch for betas, and the number from the commits. Its
  [answer about versions below 1.0](https://semantic-release.gitbook.io/semantic-release/support/faq) is why it is
  not used here.
- [covector](https://github.com/tauri-apps/tauri/blob/dev/.changes/README.md) in Tauri, and
  [release-plz](https://release-plz.dev/docs/config): alternatives above.
- [SemVer compatibility](https://doc.rust-lang.org/cargo/reference/semver.html) in the book of cargo: what the
  numbers mean below 1.0, and which changes break those who use a crate.

## References

- [ADR-0072](adr-0072-packing-for-the-stores-without-their-build-systems.md)
- `docs/VERSIONS.md`, `docs/contributing/releases.md`, `scripts/release.py`, `scripts/install.sh`,
  `.github/workflows/release.yml`
