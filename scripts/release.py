"""The version that Aratu gets next, by what the commits since the last one say of themselves.

    python3 -B scripts/release.py next [--beta]     tells it, and why. Nothing if an app would see no change
    python3 -B scripts/release.py branch [<name>]   tells the name of the branch that brings it out, or fails if it is not this
    python3 -B scripts/release.py check [<commit>]  fails if a commit since then does not say what it is, or that it breaks apps
    python3 -B scripts/release.py notes <version>   tells what is new in it, for its page on GitHub
    python3 -B scripts/release.py announce <version> [--role <id>]
                                                    tells the same in a message for Discord, as JSON. It calls who has the role
    python3 -B scripts/release.py set <version>     writes it into Cargo.toml and Cargo.lock

docs/contributing/releases.md tells how versions are made, and docs/VERSIONS.md what they promise.
"""

import argparse
import json
import pathlib
import re
import subprocess
import sys
from collections import namedtuple

REPOSITORY = "https://github.com/Salve-Software/aratu"
# What a branch has in its Cargo.toml. Only the commit of a tag has the number of a version.
BETWEEN_VERSIONS = "0.0.0-dev"
FIRST = (0, 1, 0)
FOR_APPS = {"feat": "New", "perf": "Faster", "fix": "Corrected", "revert": "Taken back"}
FOR_OURSELVES = {"bench", "build", "chore", "ci", "cleanup", "docs", "raw", "refactor", "remove", "style", "test"}
MOST_IN_A_LIST = 200
# Discord takes 4096, which is more than somebody reads in a channel.
MOST_IN_A_MESSAGE = 1800
COLOR_OF_A_MESSAGE = 0x08746A

HEADER = re.compile(r"(?P<kind>[a-z]+)(\((?P<part>[^)]+)\))?(?P<breaks>!)?: (?P<subject>\S.*)")
BREAKS = re.compile(r"^BREAKING[ -]CHANGE: (.+(\n(?![\w-]+: ).+)*)", re.M)
COMPATIBLE = re.compile(r"^Compatible: yes$", re.M)
NUMBER = re.compile(r"v?(\d+)\.(\d+)\.(\d+)(-beta\.(\d+))?")

Commit = namedtuple("Commit", "id header kind part subject breaks body")


class Version(namedtuple("Version", "major minor patch beta")):
    """`0.2.0`, or `0.2.0-beta.3`, which comes before it."""

    @classmethod
    def read(cls, text):
        found = NUMBER.fullmatch(text)
        return found and cls(*(int(found[at]) if found[at] else None for at in (1, 2, 3, 5)))

    @property
    def order(self):
        return (self.major, self.minor, self.patch, self.beta is None, self.beta or 0)

    @property
    def tag(self):
        return f"v{self}"

    # A tag is on a commit of its own, which has the number and is in no branch. It was made of this one.
    @property
    def made_of(self):
        return f"{self.tag}^{{commit}}^"

    def __str__(self):
        beta = "" if self.beta is None else f"-beta.{self.beta}"
        return f"{self.major}.{self.minor}.{self.patch}{beta}"


def git(*arguments):
    return subprocess.run(["git", *arguments], capture_output=True, text=True, check=True).stdout


def versions():
    found = filter(None, map(Version.read, git("tag", "--list", "v*").split()))
    return sorted(found, key=lambda version: version.order)


def last_stable():
    return next((version for version in reversed(versions()) if version.beta is None), None)


def commits(since=None, until="HEAD"):
    """Those that are in one and not in the other, the last one first."""
    asked = f"{since}..{until}" if since else until
    told = git("log", "--no-merges", "--format=%h%x00%s%x00%b%x01", asked)
    found = []
    for one in told.split("\x01"):
        if one.strip():
            name, header, body = one.strip("\n").split("\x00")
            said = HEADER.fullmatch(header)
            why = BREAKS.search(body)
            why = why[1].strip() if why else ("" if said and said["breaks"] else None)
            kind, part, subject = (said["kind"], said["part"], said["subject"]) if said else (None, None, header)
            found.append(Commit(name, header, kind, part, subject, why, body))
    return found


def is_for_apps(commit):
    return commit.kind in FOR_APPS or commit.breaks is not None


def after(version, changes):
    """Raises the number that an app has to see: cargo takes any other `0.1.x` for `0.1.0`, and no `0.2.0`."""
    breaks = any(commit.breaks is not None for commit in changes)
    major, minor, patch, _ = version
    if breaks:
        return Version(major + 1, 0, 0, None) if major else Version(0, minor + 1, 0, None)
    if major and any(commit.kind == "feat" for commit in changes):
        return Version(major, minor + 1, 0, None)
    return Version(major, minor, patch + 1, None)


def next_version(is_beta):
    stable = last_stable()
    changes = list(filter(is_for_apps, commits(stable and stable.made_of)))
    if not changes:
        return None, f"nothing for apps since {stable or 'the beginning'}"
    coming = after(stable, changes) if stable else Version(*FIRST, None)
    if not is_beta:
        return coming, told(coming, stable, changes)
    left_out = commits("HEAD", stable.made_of) if stable else []
    if left_out:
        names = "\n".join(f"  {commit.id} {commit.header}" for commit in left_out)
        sys.exit(f"{stable} has what this branch does not. Merge `main` into it first, for the beta to have it too:\n{names}")
    betas = [version for version in versions() if version.beta is not None and version[:3] == coming[:3]]
    earlier = [version for version in versions() if version.beta is not None and (not stable or version.order > stable.order)]
    if earlier and not any(map(is_for_apps, commits(earlier[-1].made_of))):
        return None, f"nothing for apps since {earlier[-1]}"
    beta = coming._replace(beta=betas[-1].beta + 1 if betas else 1)
    return beta, told(beta, stable, changes)


def branch(name=None):
    """The one that gathers the next version. What comes into it later may ask for another number than its name has."""
    version, why = next_version(is_beta=False)
    if not version:
        sys.exit(f"There is no version to bring out: {why}.")
    needed = f"release/{version.tag}"
    if name and name != needed:
        sys.exit(f"This is {name}, and what is in it makes {version}. Go on in a branch {needed}, made of this one.")
    return needed


def told(version, stable, changes):
    counts = [(title, sum(1 for commit in changes if commit.kind == kind)) for kind, title in FOR_APPS.items()]
    counts.append(("Not compatible", sum(1 for commit in changes if commit.breaks is not None)))
    counted = ", ".join(f"{title.lower()}: {count}" for title, count in counts if count)
    return f"{version}, after {stable or 'nothing'} ({counted})"


def items(listed):
    """The public items of docs/API.md, a method with its type, without the names of what they take."""
    found, owner = set(), "Element"
    for line in listed.splitlines():
        if line.startswith("## "):
            owner = "Element"
        shown = re.match(r"- `([^`]+)`", line)
        if shown:
            shown = shown[1]
            of = re.match(r"(struct|enum|trait|type) (\w+)", shown)
            owner = of[2] if of else owner
            if not of:
                shown = re.sub(r"(?<=[(,])( ?)(mut )?\w+: ", r"\1", shown)
            found.add(f"{owner}{shown}" if shown.startswith(".") else shown)
    return found


def lost_items(before, now):
    """What an app may have used and does not find as it was. To take a signal (`~`) too is no loss."""
    def marks(item):
        parts = item.split("~")
        return {sum(map(len, parts[:at])) for at in range(1, len(parts))}

    kept = {}
    for item in items(now):
        kept.setdefault(item.replace("~", ""), []).append(marks(item))
    is_kept = lambda item: any(marks(item) <= more for more in kept.get(item.replace("~", ""), []))
    return sorted(item for item in items(before) if not is_kept(item))


def check(base):
    stable = last_stable()
    unknown = [commit for commit in commits(base) if commit.kind not in FOR_APPS and commit.kind not in FOR_OURSELVES]
    if unknown:
        names = "\n".join(f"  {commit.id} {commit.header}" for commit in unknown)
        kinds = ", ".join([*FOR_APPS, *sorted(FOR_OURSELVES)])
        sys.exit(f"The next version is found by what commits say of themselves, as `fix(text): keep the caret`:\n{names}\nIt begins with one of {kinds}.")
    if not stable:
        return
    lost = lost_items(git("show", f"{stable.tag}:docs/API.md"), pathlib.Path("docs/API.md").read_text())
    changes = commits(stable.made_of)
    if lost and not any(commit.breaks is not None or COMPATIBLE.search(commit.body) for commit in changes):
        names = "\n".join(f"  {item}" for item in lost)
        sys.exit(
            f"Apps that use one of these do not build with it anymore, and no commit since {stable} says so:\n{names}\n"
            "Write a `!` in the commit that does it, as in `feat(ui)!: name the time zone`, and what an app has to do in its\n"
            "body, after `BREAKING CHANGE: `. If each app goes on as it is, the body says `Compatible: yes`."
        )


def notes(version):
    how = (
        f"## To use it\n\n```toml\naratu = {{ git = \"{REPOSITORY}\", tag = \"{version.tag}\" }}\n```\n\n"
        f"```sh\ncargo install --locked --git {REPOSITORY} --tag {version.tag} aratu-cli\n```\n\n"
        "The files below are the same tool, built for each computer."
    )
    if version.beta is not None:
        how = f"This is a beta: what is new in it may still change before {version._replace(beta=None)}.\n\n{how}"
    return f"{news(version)}\n\n{how}\n"


def gone_since(earlier):
    """The crates that a version had and that are not here: what became new in them later is in no version."""
    crates = git("ls-tree", "--name-only", earlier.tag, "crates/").split()
    return {pathlib.Path(crate).name.removeprefix("aratu-") for crate in crates if not pathlib.Path(crate).exists()}


def news(version):
    earlier = [other for other in versions() if other.order < version.order and (version.beta is not None or other.beta is None)]
    if not earlier:
        return f"The first version. [What there is]({REPOSITORY}/blob/{version.tag}/README.md), and [what a version promises]({REPOSITORY}/blob/{version.tag}/docs/VERSIONS.md)."
    changes = commits(earlier[-1].made_of)
    line = lambda commit: "- " + (f"**{commit.part}**: " if commit.part else "") + f"{commit.subject} ({commit.id})"
    parts, gone = [], gone_since(earlier[-1])
    breaking = [commit for commit in changes if commit.breaks is not None]
    if breaking:
        text = lambda commit: line(commit) + "".join(f"\n  {part}" for part in commit.breaks.splitlines())
        parts.append("## What an app has to change\n\n" + "\n".join(map(text, breaking)))
    for kind, title in FOR_APPS.items():
        lines = [line(commit) for commit in changes if commit.kind == kind and commit.breaks is None and commit.part not in gone]
        if lines:
            more = [f"- and {len(lines) - MOST_IN_A_LIST} more"] if len(lines) > MOST_IN_A_LIST else []
            parts.append(f"## {title}\n\n" + "\n".join(lines[:MOST_IN_A_LIST] + more))
    parts.append(f"[Every change since {earlier[-1]}]({REPOSITORY}/compare/{earlier[-1].tag}...{version.tag})")
    return "\n\n".join(parts)


def announcement(version, role=None):
    page = f"{REPOSITORY}/releases/tag/{version.tag}"
    lines, told = news(version).splitlines(), []
    while lines and len("\n".join([*told, lines[0]])) <= MOST_IN_A_MESSAGE:
        told.append(lines.pop(0))
    if lines:
        while told and (not told[-1] or told[-1].startswith("## ")):
            told.pop()
        told += ["", f"[All that is new in it]({page})"]
    embed = {"title": f"Aratu {version}", "url": page, "description": "\n".join(told).strip(), "color": COLOR_OF_A_MESSAGE}
    message = {"embeds": [embed], "allowed_mentions": {"parse": []}}
    if role:
        message |= {"content": f"<@&{role}>", "allowed_mentions": {"roles": [role]}}
    return json.dumps(message)


def set_version(version):
    for name, most in (("Cargo.toml", 1), ("Cargo.lock", None)):
        file = pathlib.Path(name)
        text, own = file.read_text(), f'version = "{BETWEEN_VERSIONS}"'
        count = text.count(own)
        if not count or most and count > most:
            sys.exit(f"{name} has {own} {count} times")
        file.write_text(text.replace(own, f'version = "{version}"'))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("next").add_argument("--beta", action="store_true")
    commands.add_parser("branch").add_argument("name", nargs="?")
    commands.add_parser("check").add_argument("since", nargs="?")
    for name in ("notes", "set"):
        commands.add_parser(name).add_argument("version", type=Version.read)
    announced = commands.add_parser("announce")
    announced.add_argument("version", type=Version.read)
    announced.add_argument("--role")
    asked = parser.parse_args()
    if asked.command == "next":
        version, why = next_version(asked.beta)
        print(why, file=sys.stderr)
        print(version or "")
    elif asked.command == "branch":
        print(branch(asked.name))
    elif asked.command == "check":
        stable = last_stable()
        check(asked.since or stable and stable.made_of)
    elif not asked.version:
        parser.error("a version is written as 0.2.0 or as 0.2.0-beta.1")
    elif asked.command == "notes":
        print(notes(asked.version), end="")
    elif asked.command == "announce":
        print(announcement(asked.version, asked.role))
    else:
        set_version(asked.version)


if __name__ == "__main__":
    main()
