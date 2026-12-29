# How a version is made

By merging. Nobody writes a number, and nobody uploads anything:

| Merged into | Makes                                    | For                          |
| ----------- | ---------------------------------------- | ---------------------------- |
| `develop`   | a beta of the next version, `0.2.0-beta.3` | those who try what is coming |
| `main`      | a version, `0.2.0`                       | everybody else               |

`develop` is where work goes, and `main` is what was brought out. Nobody pushes into either of them: GitHub takes
only pull requests whose checks have passed, and merges them with a merge commit. What a version promises is in
[`VERSIONS.md`](../VERSIONS.md), and why it is made so in
[ADR-0150](../adrs/adr-0150-versions-are-made-by-merging.md).

## What a commit has to say

The next number follows from the commits since the last version:

| Commit                                             | After `0.2.3` | From 1.0 on, after `1.2.3` |
| -------------------------------------------------- | ------------- | -------------------------- |
| `fix(text): keep the caret on its line`, `perf: …` | `0.2.4`       | `1.2.4`                    |
| `feat(ui): fold a card`                            | `0.2.4`       | `1.3.0`                    |
| `feat(ui)!: name the time zone`                    | `0.3.0`       | `2.0.0`                    |
| `docs: …`, `test: …`, `refactor: …`, `ci: …`       | none          | none                       |

The highest one of all counts, and the first version is `0.1.0`. No commit makes `1.0.0` of a `0.x`: that is
for people to decide, [when the time has come](../VERSIONS.md#when-it-is-10).

The `!` is for whatever an app has to change something for, and the body says what, for the page of the version:

```text
feat(ui)!: name the time zone

BREAKING CHANGE: `app.set_time_zone("America/Sao_Paulo", -3.0)` takes the place of
`app.set_utc_offset(-3.0)`.
```

If something of `docs/API.md` is gone or takes other types and no commit has a `!`, the checks fail and name
it. Where every app goes on as it is, as with a function that takes more than before, a body says
`Compatible: yes` instead.

`python3 -B scripts/release.py next` tells the version that `main` would get now, and `next --beta` the one of
`develop`. Each pull request has it in its summary.

## To bring out a version

Open a pull request from `develop` into `main`, once the betas were tried, and merge it. It is never squashed: it
would be one commit then, which says nothing of the others.

## To correct the version that is out

1. Branch from `main`, and open a pull request with the correction into `main`. Merged, it is `0.2.4`.
2. Open one from `main` into `develop`. Until it is merged no beta is made, as it would lack the correction.

## What the CI does

[`release.yml`](../../.github/workflows/release.yml), after each merge:

1. finds the number, and ends there if nothing is for apps
2. runs all the checks, unless the pull request had all of the branch in it: then they have passed with the very
   same files
3. builds the tool for five kinds of computers
4. writes the number into `Cargo.toml` in a commit that is in no branch, tags it, and makes its page
5. tells the channel of the secret `DISCORD_VERSIONS_WEBHOOK` on Discord what is new. With the number of a role in the
   variable `DISCORD_VERSIONS_ROLE`, a version calls who has it, and a beta calls nobody

The checks take less than ten minutes, on eight machines at once ([`check.yml`](../../.github/workflows/check.yml)).
Five of them are Macs, for which GitHub can let a job wait.

If one of the first four fails, nothing was brought out. Run the failed jobs again, or merge a correction. GitHub has
few machines with macOS, and a job that gets none within 15 minutes ends: it is started again by itself, up to nine
times. A version that is out is never changed or taken away: the next one corrects it.
