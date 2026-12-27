#!/usr/bin/env python3
"""Asks an agent to repair small screens, going only by what the compiler says of them.

    python3 bench/agents/mistakes.py ask <folder>
    python3 bench/agents/mistakes.py check <folder>

`ask` compiles the screens beside this file, each with one mistake of somebody who knows another kit,
and puts each in `<folder>/screens` with what the compiler says of it. After the agent has changed
them, `check` tells which ones compile.
"""

import pathlib
import re
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
MANIFEST = f"""[package]
name = "screens"
version = "0.0.0"
edition = "2024"

[workspace]

[dependencies]
aratu = {{ path = "{ROOT}/crates/aratu", features = ["components", "system"] }}
serde = {{ version = "1", features = ["derive"] }}
"""


def compile_screen(project, name):
    """What the compiler says of a screen, with no path of this checkout, or nothing."""
    command = ["cargo", "check", "--quiet", "--offline", "--example", name]
    done = subprocess.run(command, cwd=project, capture_output=True, text=True)
    said = done.stderr.replace(f"{ROOT}/", "aratu/").replace("examples/", "")
    said = re.sub(r"(?m)^ *= note: (the full name for the type|consider using `--verbose`).*\n", "", said)
    return said if done.returncode else ""


def ask(folder):
    project, screens = folder / "project", folder / "screens"
    shutil.rmtree(screens, ignore_errors=True)
    screens.mkdir(parents=True)
    (project / "examples").mkdir(parents=True, exist_ok=True)
    (project / "src").mkdir(exist_ok=True)
    (project / "Cargo.toml").write_text(MANIFEST)
    (project / "src/lib.rs").touch()
    for mistake in sorted((HERE / "mistakes").glob("*.rs")):
        name = f"screen{mistake.name[:2]}"
        shutil.copy(mistake, project / f"examples/{name}.rs")
        if said := compile_screen(project, name):
            shutil.copy(mistake, screens / f"{name}.rs")
            (screens / f"{name}.txt").write_text(said)
        else:
            print(f"{mistake.stem} compiles")
    print((HERE / "mistakes.md").read_text().replace("<folder>", str(screens)))


def check(folder):
    names = [path.stem for path in sorted((folder / "screens").glob("*.rs"))]
    good = 0
    for name in names:
        shutil.copy(folder / f"screens/{name}.rs", folder / f"project/examples/{name}.rs")
        said = compile_screen(folder / "project", name)
        good += not said
        if said:
            print(name, next(line for line in said.splitlines() if line.startswith("error")))
    print(f"{good} of {len(names)} compile")


if len(sys.argv) != 3 or sys.argv[1] not in ("ask", "check"):
    sys.exit(__doc__)
{"ask": ask, "check": check}[sys.argv[1]](pathlib.Path(sys.argv[2]).resolve())
