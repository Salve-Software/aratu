#!/usr/bin/env python3
"""Run the mounted row edits in both orders and print one JSON record per process."""

import argparse
import json
from pathlib import Path

from run import ROOT, measure

ARMS = {
    "aratu": [str(ROOT / "target/ship/rows"), "--backend", "layers"],
    "layers": [str(ROOT / "bench/build/appkit-row-layers")],
    "views": [str(ROOT / "bench/build/appkit-rows")],
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", type=Path, help="compare a saved rows binary with the ship build")
    parser.add_argument("--pairs", type=int, default=1, help="forward and reverse passes per size")
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("--pairs must be positive")
    arms = ARMS
    if args.before:
        arms = {"before": [str(args.before.resolve(strict=True)), "--backend", "layers"],
                "after": ARMS["aratu"]}
    for count in (100, 1000):
        for order in (list(arms), list(reversed(arms))) * args.pairs:
            for arm in order:
                result = measure([*arms[arm], "--rows", str(count), "--rounds", "5"])
                if "error" in result or result.get("rows") != count or result.get("rounds") != 5:
                    raise SystemExit(f"{arm} ({count} rows): {result}")
                print(json.dumps({"arm": arm, **result}), flush=True)


if __name__ == "__main__":
    main()
