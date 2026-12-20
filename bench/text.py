#!/usr/bin/env python3
"""Compare two ship test binaries creating and clearing 1,000 rows of two labels."""

import argparse
import json
import statistics
from pathlib import Path

from run import measure

CASES = ("repeated", "unique")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--pairs", type=int, default=3)
    args = parser.parse_args()
    builds = {"before": args.before.resolve(strict=True), "after": args.after.resolve(strict=True)}
    runs = []
    for order in (list(builds), list(reversed(builds))) * args.pairs:
        for case in CASES:
            for arm in order:
                result = measure([str(builds[arm]), "--ignored", "--nocapture", "--exact",
                                  f"text_tests::measure_{case}_row_text"])
                if "error" in result or "create_clear_ms" not in result:
                    raise SystemExit(f"{arm} {case}: incomplete run: {result}")
                runs.append({"arm": arm, "case": case, **result})
                print(json.dumps(runs[-1]), flush=True)
    print("\n| Labels | Create and clear, ms | Peak footprint, MB |")
    print("| --- | ---: | ---: |")
    for case in CASES:
        cells = []
        for key, pattern in (("create_clear_ms", "{:.2f}"), ("peak_footprint_mb", "{:.1f}")):
            values = [statistics.median(run[key] for run in runs if run["arm"] == arm and run["case"] == case)
                      for arm in builds]
            cells.append(" → ".join(pattern.format(value) for value in values))
        print(f"| {case} | {cells[0]} | {cells[1]} |")


if __name__ == "__main__":
    main()
