# How a version is made

By merging. Nobody writes a number, and nobody uploads anything:

| Branch           | Has                          | Makes                                      | Is checked for                            |
| ---------------- | ---------------------------- | ------------------------------------------ | ----------------------------------------- |
| `develop`        | all work                     | nothing                                    | what a pull request can break, or make dearer |
| `release/v0.2.0` | what goes into that version  | a beta of it with each push, `0.2.0-beta.3` | everything                                |
| `main`           | what was brought out         | the version, `0.2.0`                       | nothing again: it takes only such a branch |

Nobody pushes into `develop` or `main`: GitHub takes only pull requests whose checks have passed, and merges them with a
merge commit. What a version promises is in [`VERSIONS.md`](../VERSIONS.md), why it is made so in
[ADR-0150](../adrs/adr-0150-versions-are-made-by-merging.md), and why from a branch in
[ADR-0166](../adrs/adr-0166-checks-by-what-a-change-reaches.md).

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

`python3 -B scripts/release.py next` tells the version that `main` would get now. Each pull request has it in its
summary.

## To bring out a version

1. Make its branch of `develop`, whose name follows from the commits, and open a pull request into `main` at once. It
   gets what costs more than in the last version, and all the checks:

   ```sh
   git fetch origin && git switch --detach origin/develop
   branch="$(python3 -B scripts/release.py branch)"
   git push origin "HEAD:refs/heads/$branch"
   gh pr create --base main --head "$branch"
   ```

2. Try the beta that it makes once all checks have passed.
3. Correct what is wrong by pull requests into that branch. Each one makes another beta. If a commit asks for a larger
   number, the checks fail and name the branch to go on in.
4. Merge it. It is never squashed: it would be one commit then, which says nothing of the others.
5. If something was corrected in it, open a pull request from it into `develop` as well.

`develop` goes on meanwhile, and nothing of that gets into the version.

## To correct the version that is out

1. Make `release/v0.2.4` of `main`, and open a pull request with the correction into it. Then it goes on as above.
2. Open one from `main` into `develop`. Until it is merged no beta of the next version is made, as it would lack the
   correction.

## What the CI does

[`check.yml`](../../.github/workflows/check.yml), for each pull request into `develop` or the branch of a version:

1. finds what the change can break or make dearer: `python3 -B scripts/plan.py branch origin/develop` tells it here
   too. A change of docs needs no Mac, and most others need one
2. runs those parts, and counts those costs
3. tells the pull request what became dearer, in one comment. If nothing did, there is none

[`release.yml`](../../.github/workflows/release.yml), after each push into the branch of a version and each merge into
`main`:

1. finds the number, and makes nothing if no change is for apps
2. runs all the checks, but not in `main` if the branch had all of it: then they have passed with the very same files
3. builds the tool for five kinds of computers
4. writes the number into `Cargo.toml` in a commit that is in no branch, tags it, and makes its page
5. tells the channel of the secret `DISCORD_VERSIONS_WEBHOOK` on Discord what is new. With the number of a role in the
   variable `DISCORD_VERSIONS_ROLE`, a version calls who has it, and a beta calls nobody

Dependabot opens its pull requests on Mondays ([`dependabot.yml`](../../.github/dependabot.yml)): one for all the small
steps of crates, one for the actions, and one for each new major version of a crate.

If one of the first four fails, nothing was brought out. Run the failed jobs again, or merge a correction. GitHub has
few machines with macOS, and a job that gets none within 15 minutes ends: it is started again by itself, up to nine
times. A version that is out is never changed or taken away: the next one corrects it.
