#!/usr/bin/env python3
"""Compare two ship test binaries on a long-to-short transition in the UI host."""

import argparse
import json
from pathlib import Path

from run import measure


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    args = parser.parse_args()
    builds = {"before": args.before.resolve(strict=True), "after": args.after.resolve(strict=True)}
    for order in (list(builds), list(reversed(builds))) * 2:
        for arm in order:
            result = measure([str(builds[arm]), "--ignored", "--nocapture",
                              "--exact", "host::retention::measure_label_capacity"])
            if "error" in result or not {"labels_100", "labels_1000"} <= result.keys():
                raise SystemExit(f"{arm}: incomplete run: {result}")
            print(json.dumps({"arm": arm, **result}), flush=True)


if __name__ == "__main__":
    main()
