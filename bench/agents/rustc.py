#!/usr/bin/env python3
"""A wrapper of rustc that writes down each compilation of an app: when, how long, and its errors."""

import json
import os
import pathlib
import subprocess
import sys
import time


def kind_of(arguments):
    if "--test" in arguments:
        return "test"
    emitted = next((one for one in arguments if one.startswith("--emit")), "")
    return "build" if "link" in emitted else "check"


def diagnostics(lines):
    for line in lines.splitlines():
        if not line.startswith("{"):
            continue
        told = json.loads(line)
        if told.get("level") in ("error", "warning"):
            code = (told.get("code") or {}).get("code")
            yield {"level": told["level"], "code": code, "message": told["message"]}


def main():
    arguments = sys.argv[1:]
    is_app = pathlib.Path.cwd() == pathlib.Path(os.environ["AGENT_PROJECT"])
    if not is_app or "___" in arguments:
        os.execvp(arguments[0], arguments)
    start = time.time()
    done = subprocess.run(arguments, stderr=subprocess.PIPE, close_fds=False)
    sys.stderr.buffer.write(done.stderr)
    row = {
        "at": start,
        "seconds": time.time() - start,
        "kind": kind_of(arguments),
        "failed": done.returncode != 0,
        "diagnostics": list(diagnostics(done.stderr.decode(errors="replace"))),
    }
    with open(os.environ["AGENT_LOG"], "a") as log:
        log.write(json.dumps(row) + "\n")
    sys.exit(done.returncode)


main()
