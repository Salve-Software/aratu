"""Runs the tests of crates with each of their functions as data, so that the interpreter does all that they do.

    python3 -B scripts/as_data.py aratu-layout aratu-ui
    python3 -B scripts/as_data.py aratu-ui --only tests::stack

With an older version, the program of its tests does those of now, by a patch with what changed since: as an app in a
store does with an update. Linux has no room for new values of threads, so most crates need a Mac for that.

    python3 -B scripts/as_data.py aratu-ui --from v0.2.0

A test passes if it does as in the program itself. Nothing unwinds through data, so those that panic there as well are
left out, and told (ADR-0173)."""

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = ROOT / "target" / "as-data"
IS_APPLE = sys.platform == "darwin"
LOADED_FIRST = "DYLD_INSERT_LIBRARIES" if IS_APPLE else "LD_PRELOAD"
LIBRARY = "libaratu_as_data.dylib" if IS_APPLE else "libaratu_as_data.so"
# As `aratu build` has it for an app that takes updates.
FOR_LLVM = ["-aarch64-enable-global-merge=false", "-enable-machine-outliner=never"]
PANICKED = "panicked at"
PANICKED_IN_SILENCE = "failed to initiate panic"
LONGEST = 600


def cargo(root, *arguments, **environment):
    command = ["cargo", *arguments, "--release", "--message-format=json-render-diagnostics"]
    done = subprocess.run(command, cwd=root, env=os.environ | environment, stdout=subprocess.PIPE, text=True)
    if done.returncode:
        sys.exit(done.returncode)
    return [json.loads(line) for line in done.stdout.splitlines() if line.startswith("{")]


def build_tool():
    cargo(ROOT, "build", "-p", "aratu-as-data", CARGO_TARGET_DIR=str(TARGET / "tool"))
    return TARGET / "tool" / "release"


def sources_of(version):
    """The sources of an older version, in a folder of their own. They are put there each time, with the time of their
    commit: a cache of `target` empties the folder, and cargo takes the workspace around it then."""
    folder = TARGET / "sources" / version.replace("/", "-")
    folder.mkdir(parents=True, exist_ok=True)
    archive = folder.with_suffix(".tar")
    subprocess.run(["git", "archive", "--output", str(archive), version], cwd=ROOT, check=True)
    subprocess.run(["tar", "-x", "-f", str(archive), "-C", str(folder)], check=True)
    archive.unlink()
    return folder


def build_tests(package, tool, root=ROOT):
    """The unit tests of a crate, optimized as one, and what they were linked from beside them."""
    host = re.search(r"^host: (.*)$", subprocess.run(["rustc", "-vV"], capture_output=True, text=True).stdout, re.M)[1]
    name = host.upper().replace("-", "_")
    flags = [f"-Cllvm-args={told}" for told in FOR_LLVM]
    if not IS_APPLE:
        flags.append("-Clink-arg=-Wl,--build-id")
    built = cargo(
        root, "test", "--no-run", "--lib", "-p", package,
        CARGO_TARGET_DIR=str(TARGET), CARGO_PROFILE_RELEASE_LTO="fat", CARGO_PROFILE_RELEASE_CODEGEN_UNITS="1",
        AS_DATA_LINKER="cc", **{f"CARGO_TARGET_{name}_LINKER": str(tool / "as-data"), f"CARGO_TARGET_{name}_RUSTFLAGS": " ".join(flags)},
    )
    tests = [one for one in built if one.get("executable") and one["profile"]["test"]]
    folder = pathlib.Path(tests[-1]["manifest_path"]).parent
    return pathlib.Path(tests[-1]["executable"]), folder


class Tests:
    """The tests of a program, done by itself or by one with a patch, which can be an older one."""

    def __init__(self, program, folder, tool, patched):
        self.program, self.folder, self.patched = program, folder, patched
        self.as_data = {"AS_DATA": f"{program}.patch", LOADED_FIRST: str(tool / LIBRARY)}

    def run(self, *arguments, as_data=True):
        environment = os.environ | (self.as_data if as_data else {})
        command = [str(self.patched if as_data else self.program), *arguments]
        done = subprocess.run(command, cwd=self.folder, env=environment, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=LONGEST)
        return done.returncode, done.stdout.decode(errors="replace")

    def one_by_one(self, names, as_data=True):
        """What each test says, in the order in which they ran. The last one may have ended the program."""
        _, said = self.run("--exact", *names, "--test-threads=1", "--nocapture", as_data=as_data)
        parts = re.split(r"^test (\S+)(?: - should panic)? \.\.\. ", said, flags=re.M)
        return list(zip(parts[1::2], parts[2::2]))

    def names(self, only):
        _, said = self.run("--list", as_data=False)
        return [line.removesuffix(": test") for line in said.splitlines() if line.endswith(": test") and only in line]

    def failures(self, only):
        """The tests that do something else as data, with what they say, and how many of them did not."""
        names = self.names(only)
        panics = {name for name, said in self.one_by_one(names, as_data=False) if PANICKED in said}
        left, wrong = [name for name in names if name not in panics], []
        while left:
            code, said = self.run("--exact", *left)
            if code == 0:
                break
            if code == 101:
                wrong += [(name, said) for name in re.findall(r"^test (\S+) \.\.\. FAILED", said, re.M)]
                break
            ran = self.one_by_one(left)
            name, said = ran[-1]
            if PANICKED not in said and PANICKED_IN_SILENCE in said:
                panics.add(name)
            else:
                wrong.append((name, said))
            left = [other for other in left if other not in {name for name, _ in ran}]
        return wrong, len(names) - len(panics) - len(wrong), len(panics)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("packages", nargs="+")
    parser.add_argument("--only", default="", help="a part of the names of the tests")
    parser.add_argument("--from", dest="older", help="a tag or a commit, whose program gets a patch")
    chosen = parser.parse_args()
    tool, is_right = build_tool(), True
    for package in chosen.packages:
        programs = []
        if chosen.older:
            programs.append(build_tests(package, tool, sources_of(chosen.older))[0])
        program, folder = build_tests(package, tool)
        programs.append(program)
        subprocess.run([str(tool / "as-data"), *map(str, programs)], check=True)
        wrong, right, panics = Tests(program, folder, tool, programs[0]).failures(chosen.only)
        for name, said in wrong:
            print(f"--- {name}\n{said[-2000:]}")
        print(f"{package}: {right} tests do the same as data, {len(wrong)} do not, {panics} panic by themselves")
        is_right &= not wrong
    sys.exit(not is_right)


if __name__ == "__main__":
    main()
