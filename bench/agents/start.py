#!/usr/bin/env python3
"""Makes a project for an agent that knows nothing of Aratu, and prints what to ask of it.

    python3 bench/agents/start.py <folder> <run> <request> [react-native]

The folder gets the crates of this checkout as crates.io would have them and the tool `aratu`, once,
and a new project for each run. `<request>` is the name of a file beside this one, without its `.md`.
With `react-native` the project is one of Expo, as `create-expo-app` makes it, and the request is the same.
"""

import os
import pathlib
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
NOT_PUBLISHED = shutil.ignore_patterns("tests", "examples", "benches", "test.sh")
NOT_THERE = ("[[example]]", "[[test]]", "[[bench]]")
CLONE = ["cp", "-cR"] if sys.platform == "darwin" else ["cp", "-r", "--reflink=auto"]
WITH_REACT_NATIVE = (
    "You are in charge of the project in {project}, which `npx create-expo-app` has just made. It is an app in "
    "React Native, with Expo, for iOS and Android. Work only inside of the project. You may install packages into "
    "it from npm, and read the code of its dependencies in node_modules, and nothing else on this disk: the rest "
    "belongs to other people."
)
MAY_LOOK_UP = " You may look things up on the web."


def run(*command, cwd):
    done = subprocess.run(command, cwd=cwd, capture_output=True, text=True)
    if done.returncode:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stderr}")


def copy_crates(sources):
    shutil.copytree(ROOT / "crates", sources / "crates", ignore=NOT_PUBLISHED)
    for manifest in sources.glob("crates/*/Cargo.toml"):
        parts = re.split(r"(?m)^(?=\[)", manifest.read_text())
        manifest.write_text("".join(part for part in parts if not part.startswith(NOT_THERE)))
    workspace = (ROOT / "Cargo.toml").read_text()
    workspace = re.sub(r"(?m)^members = .*$", 'members = ["crates/*"]', workspace)
    (sources / "Cargo.toml").write_text(re.sub(r"(?m)^exclude = .*\n", "", workspace))
    shutil.copy(ROOT / "Cargo.lock", sources)


def new_project(home, run_name, request):
    """A project beside its own target, which begins as that of the folder if there is one."""
    place = home / run_name
    project = place / request
    (place / ".cargo").mkdir(parents=True)
    if (home / "target").is_dir():
        run(*CLONE, home / "target", place / "target", cwd=home)
    run(home / "bin/aratu", "new", project, cwd=home)
    manifest = project / "Cargo.toml"
    path = f"path = '{home}/aratu/crates/aratu'"
    manifest.write_text(re.sub(r"path = '[^']*'", path, manifest.read_text()))
    (place / ".cargo/config.toml").write_text(
        f'[build]\nrustc-wrapper = "{HERE}/rustc.py"\ntarget-dir = "{place}/target"\n\n'
        f'[env]\nAGENT_PROJECT = "{project}"\nAGENT_LOG = "{place}/compilations.jsonl"\n'
    )
    for step in ("check", "build", "test"):
        run("cargo", step, cwd=project)
    (place / "compilations.jsonl").unlink()
    return project


def new_project_of_expo(home, run_name, request):
    """A project of React Native, whose packages are installed once."""
    first, project = home / "expo" / request, home / run_name / request
    if not first.is_dir():
        first.parent.mkdir(parents=True, exist_ok=True)
        run("npx", "--yes", "create-expo-app@latest", request, "--yes", cwd=first.parent)
    project.parent.mkdir(parents=True)
    run(*CLONE, first, project, cwd=home)
    return project


def main():
    home, run_name, request, *framework = pathlib.Path(sys.argv[1]).resolve(), *sys.argv[2:]
    begins, asks = (HERE / f"{request}.md").read_text().split("\n", 1)
    asks = ("" if "no network on this machine" in asks else MAY_LOOK_UP) + "\n" + asks
    if framework == ["react-native"]:
        home.mkdir(parents=True, exist_ok=True)
        project = new_project_of_expo(home, run_name, request)
        print((WITH_REACT_NATIVE + asks).format(project=project))
        return
    text = begins + asks
    if not (home / "aratu").is_dir():
        copy_crates(home / "aratu")
        run("cargo", "install", "--debug", "--path", "crates/aratu-cli", "--root", home, cwd=ROOT)
    # What was built with other settings than the agent has is built again, and it waits for that.
    for name in [name for name in os.environ if name.startswith(("CARGO_", "RUSTC_"))]:
        del os.environ[name]
    if not (home / "target").is_dir():
        new_project(home, "first", request)
        (home / "first/target").rename(home / "target")
        shutil.rmtree(home / "first")
    project = new_project(home, run_name, request)
    print(text.format(project=project, tool=home / "bin/aratu", crates=home / "aratu/crates"))


main()
