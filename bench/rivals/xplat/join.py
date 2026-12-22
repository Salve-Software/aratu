#!/usr/bin/env python3
"""Registers the Aratu app in a clone of xplat-benchmarks.

    python3 bench/rivals/xplat/join.py bench/build/rivals/xplat-benchmarks
"""

import pathlib
import sys

APP = """  {
    id: 'aratu',
    title: 'Aratu',
    dir: 'apps/aratu',
    sharedDir: 'apps/aratu/shared',
    bundleId: { ios: 'org.xplatbench.aratu', android: 'org.xplatbench.aratu' },
    androidActivity: 'dev.aratu.AratuActivity',
    notes: [
      'layout is the whole update of the frame: elements, reactive graph, layout and shaped text.',
      'work adds to it handing the frame over to be drawn, which on Android another thread does.',
      'list-scroll: rows are measured as they come and recycled by kind.',
    ],
  },
"""


def insert(path: pathlib.Path, text: str, before: str, after: str) -> None:
    """Inserts `text` before the first `before` that follows `after`, once."""
    source = path.read_text()
    if text in source:
        return
    at = source.index(before, source.index(after))
    path.write_text(source[:at] + text + source[at:])


def main() -> None:
    clone = pathlib.Path(sys.argv[1])
    insert(clone / "scenarios/src/protocol.ts", "\n  | 'aratu'", ";", "export type AppId =")
    insert(clone / "harness/src/apps.ts", APP, "];", "export const APPS")


if __name__ == "__main__":
    main()
