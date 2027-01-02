"""What the CI has to check, told by what a branch changes. GitHub has few Macs, so nothing asks for one in vain.

    python3 -B scripts/plan.py branch <commit>   what differs from where it left the commit can break or make dearer
    python3 -B scripts/plan.py merged <commit>   all that needs no Mac, and the rest if other crates are used since then
    python3 -B scripts/plan.py version           everything, as each version needs it

It writes JSON: `parts` are those of scripts/check.sh and `costs` those of scripts/cost.py, each with its machine. A
change reaches the crates that are built with it, by their dependencies, features and systems (ADR-0166)."""

import argparse
import json
import pathlib
import re
import subprocess
import sys
from collections import namedtuple

ROOT = pathlib.Path(__file__).resolve().parent.parent
MAC, LINUX, ARM = "macos-latest", "ubuntu-latest", "ubuntu-24.04-arm"
FOR_MAC, FOR_LINUX, FOR_ARM = "aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"
FOR_ANDROID, FOR_IPHONE, FOR_SIMULATOR = "aarch64-linux-android", "aarch64-apple-ios", "aarch64-apple-ios-sim"

SYSTEMS = {
    "linux": {"target_os": "linux", "unix": True},
    "android": {"target_os": "android", "unix": True},
    "apple": {"target_os": "ios", "target_vendor": "apple", "unix": True},
}
# Names of folders and files, without their ending, that only one system sees.
OF_SYSTEM = {"android": "android", "java": "android"} | dict.fromkeys(["apple", "ios", "macos", "uikit", "appkit"], "apple")
# What is in no app: tests, and the phone without a window that they run in.
OF_TESTS = {"tests", "headless"}
OF_KIND = {".java": "android", ".m": "apple", ".metal": "apple", ".swift": "apple"}

# What decides how everything is built or checked.
OF_ALL = re.compile(r"Cargo\.(toml|lock)|clippy\.toml|\.cargo/.*|\.github/workflows/check\.yml|scripts/(check\.sh|plan\.py)")
OF_NO_CRATE = re.compile(r"scripts/.*|\.github/.*|\.githooks/.*|\.gitignore|LICENSE-.*")
TOOL, COUNTER, SMALL_APP = "aratu-cli", "frame-cost", "starter"
APPS = ["push", "services", "shopping"]
# What runs functions that came as data, and what brings them to an app.
AS_DATA, UPDATES = {"aratu-interpreter", "aratu-patch", "aratu-as-data"}, "aratu-updates"
# The crates whose screens the counter has beside those of the elements, which need all the others.
WITH_SCREENS = ["aratu-charts", "aratu-maps", "aratu-writing"]

Change = namedtuple("Change", "crate system is_test")
Job = namedtuple("Job", "name parts runner targets")

ON_LINUX = [
    Job("Source, and lints for Linux", ["source", "lint-linux"], LINUX, FOR_LINUX),
    Job("Java, and lints for Android", ["java", "lint-android"], LINUX, FOR_ANDROID),
    Job("App for Android", ["app-android"], LINUX, FOR_ANDROID),
    Job("Update for Android", ["app-update"], LINUX, FOR_ANDROID),
    Job("Tests of the engine and the tool", ["test-engine"], ARM, FOR_ARM),
    Job("Tests of the interface", ["test-ui"], ARM, FOR_ARM),
    Job("Tests of the examples", ["test-examples"], ARM, FOR_ARM),
    Job("Tests as data", ["test-as-data"], ARM, FOR_ARM),
]
ON_A_MAC = Job("Pixels, and lints for Apple", ["test-pixels", "lint-macos", "lint-ios", "app-apple"], MAC, FOR_SIMULATOR)
FOR_A_VERSION = [
    Job("All tests on a Mac", ["test-engine", "test-ui", "test-examples", "test-pixels"], MAC, FOR_MAC),
    Job("Lints and apps for Apple", ["lint-macos", "lint-ios", "app-apple"], MAC, f"{FOR_IPHONE} {FOR_SIMULATOR}"),
    Job("Tests of the interface as data", ["test-ui-as-data"], ARM, FOR_ARM),
    Job("Tests of the interface in the last version", ["test-ui-as-update"], MAC, FOR_MAC),
]
FRAMES = {"name": "a frame", "of": "frames", "runner": LINUX, "targets": FOR_LINUX, "words": ""}
APP_FOR_ANDROID = {"name": "an app for Android", "of": "android", "runner": LINUX, "targets": FOR_ANDROID, "words": ""}
APP_FOR_IPHONES = {"name": "an app for iPhones", "of": "ios", "runner": MAC, "targets": FOR_SIMULATOR, "words": ""}


def is_met(condition, system):
    """Whether a crate is needed on a system, by the `cfg(…)` of its dependency."""
    words = iter(re.findall(r'\w+(?: *= *"[^"]*")?|[(),]', condition))
    facts = SYSTEMS[system]

    def read():
        word = next(words)
        if word in ("cfg", "all", "any", "not"):
            next(words)
            parts, end = [], ","
            while end == ",":
                parts.append(read())
                end = next(words)
            return {"cfg": all, "all": all, "any": any, "not": lambda parts: not parts[0]}[word](parts)
        name, _, value = (part.strip(' "') for part in word.partition("="))
        return facts.get(name) == value if value else bool(facts.get(name))

    return read()


class Crates:
    """Those of the workspace, by what `cargo metadata --no-deps` says of them."""

    def __init__(self, metadata):
        self.all = {crate["name"]: crate for crate in metadata["packages"]}
        root = pathlib.Path(metadata["workspace_root"])
        places = ((pathlib.Path(crate["manifest_path"]).parent.relative_to(root), name) for name, crate in self.all.items())
        self.at = {place.as_posix(): name for place, name in places}

    def around(self, file):
        found = (self.at.get(folder.as_posix()) for folder in pathlib.PurePosixPath(file).parents)
        return next(filter(None, found), None)

    def built_with(self, roots, system, tests=False):
        """The names of all that is in these crates on a system, with what their tests need as well."""
        features = {}
        waiting = [(root, frozenset(["default"])) for root in roots]
        while waiting:
            name, asked = waiting.pop()
            known = features.get(name)
            if known is not None and asked <= known:
                continue
            features[name] = asked = asked | (known or frozenset())
            crate = self.all[name]
            brought, passed_on = self.asked_by(crate, asked)
            for needed in crate["dependencies"]:
                other = needed["name"]
                is_there = not needed["optional"] or other in brought
                is_wanted = needed["kind"] != "dev" or tests and name in roots
                on_system = not needed["target"] or is_met(needed["target"], system)
                if other in self.all and is_there and is_wanted and on_system:
                    default = ["default"] if needed["uses_default_features"] else []
                    waiting.append((other, frozenset([*needed["features"], *default, *passed_on.get(other, [])])))
        return set(features)

    def is_seen_on(self, name, system):
        """Not if the others need it only on another system, as they do the one that calls Java."""
        uses = [needed for crate in self.all.values() for needed in crate["dependencies"] if needed["name"] == name]
        return not uses or any(not needed["target"] or is_met(needed["target"], system) for needed in uses)

    @staticmethod
    def asked_by(crate, features):
        """The optional crates that features bring, and what they ask of others."""
        brought, passed_on, seen, waiting = set(), {}, set(), list(features)
        while waiting:
            feature = waiting.pop()
            if feature in seen:
                continue
            seen.add(feature)
            other, slash, of_other = feature.partition("/")
            if feature.startswith("dep:"):
                brought.add(feature[4:])
            elif slash:
                passed_on.setdefault(other.rstrip("?"), []).append(of_other)
                if not other.endswith("?"):
                    brought.add(other)
            else:
                waiting += crate["features"].get(feature, [])
        return brought, passed_on

    def tested_in(self, part):
        """As scripts/check.sh has them."""
        def is_of(place, name):
            if not place.startswith("crates/"):
                return part == "test-examples" and place.startswith(("examples/", "bench/rivals/"))
            has_interface = "aratu-ui" in {name, *(needed["name"] for needed in self.all[name]["dependencies"])}
            return part == ("test-ui" if has_interface else "test-engine")

        return [name for place, name in self.at.items() if is_of(place, name)]


def changes_of(files, crates):
    """What each file is a part of, or nothing if one of them is of all."""
    found = set()
    for file in files:
        if OF_ALL.fullmatch(file):
            return None
        crate = crates.around(file)
        # The tool brings the documents and some of the examples, as `aratu docs` shows them.
        if file.startswith("docs/") or "/" not in file and file.endswith(".md") or file.startswith("examples/"):
            found.add(Change(TOOL, None, True))
        elif not crate and not OF_NO_CRATE.fullmatch(file):
            return None
        if crate:
            path = pathlib.PurePosixPath(file)
            words = [*path.parts[2:-1], path.name.split(".")[0]]
            system = next((OF_SYSTEM[word] for word in words if word in OF_SYSTEM), OF_KIND.get(path.suffix))
            found.add(Change(crate, system, not OF_TESTS.isdisjoint(words)))
    return found


def is_in(changes, built, system):
    """Whether what is shipped changes, on a system."""
    return any(change.crate in built and change.system in (None, system) and not change.is_test for change in changes)


def is_seen(changes, crates, system):
    """Whether the lints of a system have something else to look at than what the tool only shows."""
    shown = Change(TOOL, None, True)
    return any(it.system in (None, system) and crates.is_seen_on(it.crate, system) for it in changes - {shown})


def parts_of(changes, files, crates):
    """What a change can break, for the parts that need no Mac."""
    names = {change.crate for change in changes}
    yield "source"
    if is_seen(changes, crates, "linux"):
        yield "lint-linux"
    of_java = ("scripts/check_java.sh", "scripts/android_versions.py")
    if any(file.endswith(".java") or file in of_java for file in files):
        yield "java"
    if is_seen(changes, crates, "android"):
        yield "lint-android"
    if is_in(changes, crates.built_with(APPS, "android") | {TOOL}, "android"):
        yield "app-android"
    if is_in(changes, AS_DATA | {UPDATES, TOOL}, "android"):
        yield "app-update"
    if names & AS_DATA:
        yield "test-as-data"
    for part in ("test-engine", "test-ui", "test-examples"):
        if names & crates.built_with(crates.tested_in(part), "linux", tests=True):
            yield part


def parts_on_a_mac(changes, crates):
    if not is_seen(changes, crates, "apple"):
        return []
    of_apps = Change(TOOL, "apple", False) in changes
    return ["test-pixels", "lint-macos", "lint-ios", *(["app-apple"] if of_apps else [])]


def costs_of(changes, crates):
    """What a change can make dearer. An iPhone is asked only about what it alone has, as that takes a Mac."""
    counted = crates.built_with([COUNTER], "linux")
    if is_in(changes, counted, "linux"):
        apart = {name: crates.built_with([name], "linux") for name in WITH_SCREENS}
        of_elements = crates.built_with(["aratu-ui"], "linux")
        shared = counted - {name for name, built in apart.items() for name in built - of_elements}
        words = [] if is_in(changes, shared, "linux") else [n for n, built in apart.items() if is_in(changes, built, "linux")]
        yield FRAMES | {"words": " ".join(words)}
    on_android = crates.built_with([SMALL_APP], "android") | {TOOL}
    if is_in(changes, on_android, "android"):
        yield APP_FOR_ANDROID
    of_iphones = {change for change in changes if change.system == "apple" or change.crate not in on_android}
    if is_in(of_iphones, crates.built_with([SMALL_APP], "apple") | {TOOL}, "apple"):
        yield APP_FOR_IPHONES


def with_some(jobs, wanted):
    """The jobs that have something to do, with that alone."""
    left = (job._replace(parts=[part for part in job.parts if part in wanted]) for job in jobs)
    return [job for job in left if job.parts]


def plan(mode, files, crates):
    everything = [part for job in ON_LINUX for part in job.parts]
    if mode == "version":
        return ON_LINUX + FOR_A_VERSION, [FRAMES, APP_FOR_ANDROID, APP_FOR_IPHONES]
    changes = changes_of(files, crates)
    lints_and_pixels = with_some([ON_A_MAC], ["test-pixels", "lint-macos", "lint-ios"])
    if mode == "merged":
        return ON_LINUX + (lints_and_pixels if changes is None else []), []
    if changes is None:
        return ON_LINUX + lints_and_pixels, [FRAMES, APP_FOR_ANDROID]
    jobs = with_some(ON_LINUX, [*parts_of(changes, files, crates)]) + with_some([ON_A_MAC], parts_on_a_mac(changes, crates))
    of_script = [FRAMES, APP_FOR_ANDROID] if "scripts/cost.py" in files else []
    return jobs, of_script or [*costs_of(changes, crates)]


def told(jobs, costs):
    """The two lists as the matrix of a workflow takes them."""
    parts = [job._asdict() | {"parts": " ".join(job.parts)} for job in jobs]
    return {"parts": parts, "costs": costs}


def output(*command):
    return subprocess.run(command, cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("mode", choices=["branch", "merged", "version"])
    parser.add_argument("commit", nargs="?")
    asked = parser.parse_args()
    if (asked.mode == "version") == bool(asked.commit):
        parser.error("`branch` and `merged` are compared with a commit, and a version with none")
    crates = Crates(json.loads(output("cargo", "metadata", "--no-deps", "--format-version", "1")))
    changed = output("git", "diff", "--name-only", "-z", f"{asked.commit}...HEAD") if asked.commit else ""
    jobs, costs = plan(asked.mode, [file for file in changed.split("\0") if file], crates)
    for name, listed in told(jobs, costs).items():
        print(f"{name}={json.dumps(listed)}")
    lines = [f"- {job.name}: {' '.join(job.parts)}" for job in jobs]
    lines += [f"- Cost of {cost['name']}{', only ' + cost['words'] if cost['words'] else ''}" for cost in costs]
    print("## What is checked\n\n" + "\n".join(lines), file=sys.stderr)


if __name__ == "__main__":
    main()
