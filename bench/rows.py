#!/usr/bin/env python3
"""Run the mounted row edits in both orders and print one JSON record per process."""

import json

from run import ROOT, measure

ARMS = {
    "aratu": [str(ROOT / "target/ship/rows"), "--backend", "layers"],
    "layers": [str(ROOT / "bench/build/appkit-row-layers")],
    "views": [str(ROOT / "bench/build/appkit-rows")],
}


def main():
    for count in (100, 1000):
        for order in (list(ARMS), list(reversed(ARMS))):
            for arm in order:
                result = measure([*ARMS[arm], "--rows", str(count), "--rounds", "5"])
                if "error" in result or result.get("rows") != count or result.get("rounds") != 5:
                    raise SystemExit(f"{arm} ({count} rows): {result}")
                print(json.dumps({"arm": arm, **result}), flush=True)


if __name__ == "__main__":
    main()
