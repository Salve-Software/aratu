"""What a branch costs the apps: the instructions of a frame, and the bytes of a small app.

    python3 -B scripts/cost.py frames <commit> [<word>…]  this working copy, against where it left the commit
    python3 -B scripts/cost.py cold <commit> [<word>…]    cycles of frames that find nothing in the caches, on a Mac
    python3 -B scripts/cost.py android|ios <commit>       the same for `examples/starter`, as it ships
    python3 -B scripts/cost.py twice [<word>…]            one program two times, which tells what is noise
    python3 -B scripts/cost.py table <commit> <file>…     one table of what `--to <file>` wrote on several machines

With a word only the screens that have it in their names are counted, or those of the crate of that name. What costs more than a limit fails, unless a
commit of the branch says why in its message:

    Costs: a text looks for links

On a Mac the system counts the instructions. On Linux it is Valgrind, which has to be installed (ADR-0155)."""

import argparse
import filecmp
import os
import pathlib
import re
import shutil
import statistics
import subprocess
import sys
from collections import namedtuple

ROOT = pathlib.Path(__file__).resolve().parent.parent
PLACE = ROOT / "target" / "cost"
# Both sides are built here, one after the other, so that cargo builds again only what differs.
TREE = PLACE / "tree"
COUNTER, APP = pathlib.Path("bench/frames"), "starter"
# The functions that run first, some of which get other names with time (ADR-0079).
ORDER = pathlib.Path("crates/aratu-cli/src/order/android.txt")
# In per cent. A build with other code in it moves a screen by up to 2.6, and all of them by 0.7. The cycles of a cold
# frame move by up to 10.
LIMITS = {"screen": 3.0, "cold": 10.0, "all": 1.0, "app": 0.5, "order": -10.0}
# In per cent too. The same program moves some painted screens by 1.5 from one run to the next, on the machines of GitHub.
DOUBTFUL = 1.0
WHY = re.compile(r"^Costs: *(\S.*)$", re.MULTILINE)
DUMP = re.compile(r"^desc: Trigger: Client Request: (.*)$", re.MULTILINE)
# Not `summary`, which also has what other threads did since they began.
TOTAL = re.compile(r"^totals: (\d+)", re.MULTILINE)
# Fewer screens move together by more than the limit of all, so then each one is judged by itself.
ENOUGH_FOR_A_MEAN = 20
# The bot finds what it wrote before by the first word, and writes nothing new if nothing costs more.
MORE, NO_MORE = "<!-- cost: more -->", "<!-- cost: as before -->"
SHOWN = {"nothing": "Aratu alone", "surfaces": "Painted for Android", "layers": "Given to Core Animation"}


class Row(namedtuple("Row", "of where what size before now")):
    @property
    def change(self):
        return 100 * (float(self.now) / float(self.before) - 1) if self.before else None

    @property
    def is_past(self):
        if self.change is None:
            return False
        limit = LIMITS[self.of]
        return self.change < limit if limit < 0 else self.change > limit

    def __str__(self):
        numbers = [f"{float(it):,.0f}" if it and self.of != "all" else "" for it in (self.size, self.before, self.now)]
        change = "new" if self.change is None else f"{self.change:+.1f}%"
        change = f"**{change}**" if self.is_past else change
        return f"| {' | '.join([SHOWN.get(self.where, self.where), self.what, *numbers, change])} |"


def run(*command, cwd=ROOT, **options):
    return subprocess.run([str(word) for word in command], cwd=cwd, check=True, text=True, **options)


def output(*command, cwd=ROOT):
    return run(*command, cwd=cwd, stdout=subprocess.PIPE).stdout.strip()


def go_back_to(commit):
    if not TREE.exists():
        run("git", "worktree", "add", "--quiet", "--force", "--detach", TREE, commit)
    run("git", "checkout", "--quiet", "--force", "--detach", commit, cwd=TREE)
    run("git", "clean", "--quiet", "--force", "-d", cwd=TREE)


def files_in(tree, *parts):
    names = output("git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", *parts, cwd=tree).split("\0")
    return {name for name in names if name and (tree / name).is_file()}


def bring_what_is_here(*parts):
    """Takes over what differs, also if it is not committed. Its time is that of the copy, by which cargo sees it."""
    here = files_in(ROOT, *parts)
    for name in files_in(TREE, *parts) - here:
        gone = TREE / name
        gone.unlink()
        # Cargo takes an empty folder in `crates` for a crate without a manifest.
        for folder in gone.parents:
            if folder == TREE or any(folder.iterdir()):
                break
            folder.rmdir()
    for name in here:
        there = TREE / name
        if not there.exists() or not filecmp.cmp(ROOT / name, there, shallow=False):
            there.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, there)


def counter(name):
    """Built as apps are shipped, since a release build puts other functions into one another."""
    run("cargo", "build", "--profile", "ship", "--package", "frame-cost", "--target-dir", PLACE / "build", cwd=TREE)
    return shutil.copy2(PLACE / "build/ship/frame-cost", PLACE / name)


def counter_before(commit):
    """The counter as it is here with the framework of the commit, or as it was there if that has another interface."""
    go_back_to(commit)
    if not (TREE / COUNTER).exists():
        return None
    bring_what_is_here(COUNTER)
    try:
        return counter("before")
    except subprocess.CalledProcessError:
        go_back_to(commit)
        return counter("before")


def counter_now():
    bring_what_is_here()
    return counter("now")


def told(dump):
    """What Callgrind wrote down for a screen: its name, and the instructions of one of its frames."""
    label, total = DUMP.search(dump), TOTAL.search(dump)
    if not (label and total):
        return None
    *name, frames = label[1].split("\t")
    return tuple(name), int(total[1]) / int(frames)


def counted(program, words):
    """The instructions of a frame, by what shows it, screen and size."""
    if sys.platform == "darwin":
        rows = (line.rsplit("\t", 1) for line in output(program, *words).splitlines())
        return {tuple(name.split("\t")): float(count) for name, count in rows}
    dumps = PLACE / f"dumps-{program.name}"
    shutil.rmtree(dumps, ignore_errors=True)
    dumps.mkdir(parents=True)
    callgrind = ["valgrind", "--quiet", "--tool=callgrind", f"--callgrind-out-file={dumps}/out"]
    # A large block always comes from the system, which empties it. One that was used before is emptied by the program,
    # and changes elsewhere decide which of the two it is (ADR-0155).
    memory = {**os.environ, "MALLOC_MMAP_THRESHOLD_": "131072"}
    run(*callgrind, program, *words, stdout=subprocess.DEVNULL, env=memory)
    return dict(filter(None, (told(dump.read_text(errors="replace")) for dump in dumps.iterdir())))


def frames(before, now, words):
    was, found = counted(before, words) if before else {}, counted(now, words)
    doubtful = doubtful_screens(was, found)
    if doubtful:
        was, found = least(was, counted(before, doubtful)), least(found, counted(now, doubtful))
    return [Row("screen", *name, was.get(name), count) for name, count in sorted(found.items())]


def doubtful_screens(was, found):
    """The names of the screens that seem to cost more, to be counted again."""
    return sorted({name[1] for name, count in found.items() if name in was and count > was[name] * (1 + DOUBTFUL / 100)})


def least(counts, again):
    return {name: min(count, again.get(name, count)) for name, count in counts.items()}


def cold_frames(before, now, words):
    """In turns, and the least of three for each: the rest is what else runs on the machine."""
    runs = [[counted(program, ["--cold", *words]) for program in (before, now) if program] for _ in range(3)]
    least = [{name: min(run[of][name] for run in runs) for name in runs[0][of]} for of in range(len(runs[0]))]
    was, count = least if before else ({}, *least)
    return [Row("cold", *name, was.get(name), found) for name, found in sorted(count.items())]


def bytes_of_app(system):
    target = PLACE / "build"
    build = ["cargo", "aratu", "build", system, "--package", APP, "--profile", "ship"]
    run(*build, cwd=TREE, env={**os.environ, "CARGO_TARGET_DIR": str(target)}, stdout=subprocess.DEVNULL)
    # That of a simulator, as one for a phone has to be signed by somebody.
    found = {
        "android": f"aarch64-linux-android/ship/{APP}-apk/lib/lib{APP}.so",
        "ios": f"aarch64-apple-ios-sim/ship/{APP}.app/{APP}",
    }
    return (target / found[system]).stat().st_size


def app(system, base):
    go_back_to(base)
    before = bytes_of_app(system)
    bring_what_is_here()
    name = {"android": "Android", "ios": "iOS"}[system]
    yield Row("app", name, "A small app", None, before, bytes_of_app(system))
    if system == "android":
        yield Row("order", name, "Its functions in order, since the list was made", None, *functions_in_order())


def functions_in_order():
    """Of the small app, as the list was made and now."""
    lists = (line.split() for line in (ROOT / ORDER).read_text().splitlines())
    made = next(int(words[1]) for words in lists if words[0] == APP)
    found = PLACE / f"build/aarch64-linux-android/ship/deps/lib{APP}.order"
    return made, len(found.read_text().splitlines())


def means(rows):
    """How the screens of each kind changed together, in the geometric mean."""
    known = [row for row in rows if row.of in ("screen", "cold") and row.before]
    for where in sorted({row.where for row in known}):
        parts = [float(row.now) / float(row.before) for row in known if row.where == where]
        if len(parts) >= ENOUGH_FOR_A_MEAN:
            yield Row("all", where, "All screens, in the mean", None, 1.0, statistics.geometric_mean(parts))


def listed(rows):
    head = "| | | Size | Before | Now | |\n| --- | --- | ---: | ---: | ---: | ---: |"
    return "\n".join([head, *map(str, rows)])


def table(rows):
    """Those that changed most come first, after the means."""
    rows = [*means(rows), *sorted(rows, key=lambda row: -abs(row.change or 0.0))]
    return listed(rows), [row for row in rows if row.is_past]


def comment(past, why, base):
    """What a pull request is told, for the one who reads it and has not asked."""
    if not past:
        return f"{NO_MORE}\n**Nothing costs more than the limits any longer**, against `{base[:8]}`.\n"
    if why:
        reason = "Its commits say why: " + "; ".join(why) + "."
    else:
        reason = "The checks fail until it costs less, or a commit says why it has to: `Costs: …`"
    what = "Instructions of a frame, and bytes of a small app"
    return f"{MORE}\n**This makes apps dearer.** {what}, against `{base[:8]}`:\n\n{listed(past)}\n\n{reason}\n"


def judged(rows, base, told=None):
    """Prints the table, writes the comment to a file, and returns the exit code."""
    shown, past = table(rows)
    print(f"## What it costs\n\nInstructions of a frame, and bytes of a small app, against `{base[:8]}`.\n\n{shown}")
    why = WHY.findall(output("git", "log", "--format=%B", f"{base}..HEAD"))
    if told:
        told.write_text(comment(past, why, base))
    if past and why:
        print("\nWhat costs more has a reason: " + "; ".join(why) + ".")
    elif past:
        limits = "{screen:g}% for a screen, {all:g}% for all of them and {app:g}% for the app".format(**LIMITS)
        print(f"\n{len(past)} went past the limits, which are {limits}.")
        if any(row.of == "order" for row in past):
            print("The list of functions got old, and `scripts/order/find.py` makes it again.")
        print("If it has to be so, a commit says why: `Costs: …`")
        return 1
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("what", choices=["frames", "cold", "android", "ios", "twice", "table"])
    parser.add_argument("words", nargs="*", help=argparse.SUPPRESS)
    parser.add_argument("--to", type=pathlib.Path, metavar="FILE", help="writes the numbers there, and judges nothing")
    parser.add_argument("--comment", type=pathlib.Path, metavar="FILE", help="writes there what to tell the pull request")
    options = parser.parse_args()
    PLACE.mkdir(parents=True, exist_ok=True)
    if options.what == "twice":
        go_back_to("HEAD")
        now = counter_now()
        print(table(frames(now, now, options.words))[0])
        return 0
    if not options.words:
        parser.error("against which commit?")
    commit, *words = options.words
    base = output("git", "merge-base", "HEAD", commit)
    if options.what == "table":
        lines = (line for file in words for line in pathlib.Path(file).read_text().splitlines())
        return judged([Row(*line.split("\t")) for line in lines], base, options.comment)
    if options.what == "cold":
        print(table(cold_frames(counter_before(base), counter_now(), words))[0])
        return 0
    if options.what == "frames":
        rows = frames(counter_before(base), counter_now(), words)
    else:
        rows = list(app(options.what, base))
    if not options.to:
        return judged(rows, base)
    options.to.write_text("".join("\t".join("" if it is None else str(it) for it in row) + "\n" for row in rows))
    return 0


if __name__ == "__main__":
    sys.exit(main())
