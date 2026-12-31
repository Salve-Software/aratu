#!/usr/bin/env python3
"""Prints what to ask of an agent that looks for errors in a finished app, which is on a phone already.

    python3 bench/agents/test.py <request> <package> <folder for pictures>
"""

import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent


def request_of(name):
    """What the user wants, without who is asked and what they may read."""
    asks = (HERE / f"{name}.md").read_text()
    begins = asks.index("Build this app there:") + len("Build this app there:")
    return asks[begins : asks.index("There is no screen")].strip()


def main():
    name, package, pictures = sys.argv[1:]
    checks = (HERE / f"checks/{name}.md").read_text().split("\n## ", 1)[1]
    given = {
        "request": request_of(name),
        "checks": "## " + checks.strip(),
        "package": package,
        "pictures": pathlib.Path(pictures).resolve(),
        "hand": f"python3 {HERE}/hand/hand.py",
    }
    print((HERE / "tester.md").read_text().format(**given))


main()
