#!/usr/bin/env python3
"""Tells what an agent did to make an app: how long it took, what it read and what it compiled.

    python3 bench/agents/report.py <folder> <transcript.jsonl>
"""

import collections
import datetime
import json
import pathlib
import re
import sys

INPUTS = ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens")
WRITES_CODE = re.compile(r">\s*\S*src/[\w/]+\.rs|write_text|open\([^)]*['\"]w['\"]")


def steps_of(transcript):
    """The time, the tokens of the context and the call of each tool that the agent used."""
    for line in open(transcript):
        row = json.loads(line)
        if row.get("type") != "assistant":
            continue
        at = datetime.datetime.fromisoformat(row["timestamp"].replace("Z", "+00:00"))
        context = sum(row["message"].get("usage", {}).get(name, 0) for name in INPUTS)
        calls = [part for part in row["message"]["content"] if part["type"] == "tool_use"]
        yield at.timestamp(), context, calls


def writes_code(call):
    given = call["input"]
    if call["name"] in ("Write", "Edit"):
        return "/src/" in given["file_path"]
    return bool(WRITES_CODE.search(given.get("command", "")))


def main():
    home, transcript = pathlib.Path(sys.argv[1]), sys.argv[2]
    steps = list(steps_of(transcript))
    start, end = steps[0][0], steps[-1][0]
    first = next((step for step in steps if any(map(writes_code, step[2]))), steps[-1])
    calls = sum(len(step[2]) for step in steps)
    print(f"{(end - start) / 60:.1f} minutes, {calls} calls of tools")
    print(f"first code after {(first[0] - start) / 60:.1f} minutes, with {first[1]:,} tokens")
    print(f"{max(step[1] for step in steps):,} tokens at the end")

    rows = [json.loads(line) for line in open(home / "compilations.jsonl")]
    failed = [row for row in rows if row["failed"]]
    print(f"{len(rows)} compilations, {len(failed)} failed")
    told = collections.Counter()
    for row in failed:
        errors = [one for one in row["diagnostics"] if one["level"] == "error" and one["code"]]
        told.update((one["code"], one["message"]) for one in errors)
    for (code, message), count in told.most_common():
        print(f"  {count}x {code}: {message}")


main()
