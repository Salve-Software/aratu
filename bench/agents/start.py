#!/usr/bin/env python3
"""Makes a project for an agent that knows nothing of Aratu, and prints what to ask of it.

    python3 bench/agents/start.py <folder> <run> <request>

The folder gets the crates of this checkout as crates.io would have them and the tool `aratu`, once,
and a new project for each run. `<request>` is the name of a file beside this one, without its `.md`.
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


def main():
    home, run_name, request = pathlib.Path(sys.argv[1]).resolve(), *sys.argv[2:]
    text = (HERE / f"{request}.md").read_text()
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
