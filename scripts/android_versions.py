#!/usr/bin/env python3
"""Finds what our Java calls of an Android that is newer than the oldest which an app runs on.

    python3 scripts/android_versions.py <api-versions.xml> <folder with classes>

There such a call ends the app, and the compiler says nothing of it. It is right in a method that asks for
`Build.VERSION.SDK_INT`, or calls one of its class that answers yes or no by it, and in a method or a class
that says `@TargetApi`, as whoever calls it has asked. The table is that of the SDK, in
`platforms/android-*/data`.
"""

import pathlib
import re
import struct
import sys
import xml.etree.ElementTree as xml

ROOT = pathlib.Path(__file__).resolve().parent.parent
VERSION = ("android/os/Build$VERSION", "SDK_INT")
OPERANDS = (
    {18: 1, 16: 1, 188: 1, 17: 2, 19: 2, 20: 2, 132: 2, 185: 4, 186: 4, 197: 3, 200: 4, 201: 4}
    | dict.fromkeys([*range(21, 26), *range(54, 59), 169], 1)
    | dict.fromkeys([*range(153, 169), *range(178, 185), 187, 189, 192, 193, 198, 199], 2)
)
WITH_REFERENCE = {18, 19, *range(178, 188), 189, 192, 193}


def oldest():
    return int(re.search(r"const MIN_SDK: u32 = (\d+)", (ROOT / "crates/aratu-cli/src/android.rs").read_text())[1])


class Table:
    """Since which version Android has a class, a method or a field."""

    def __init__(self, file):
        self.classes = {each.get("name"): each for each in xml.parse(file).getroot().iter("class")}

    def since(self, owner, member=None):
        known = self.classes.get(owner)
        if known is None:
            return None
        of_class = version(known.get("since"))
        if member is None:
            return of_class
        for each in known:
            if each.tag in ("method", "field") and each.get("name") == member:
                return max(of_class, version(each.get("since") or known.get("since")))
        above = [self.since(each.get("name"), member) for each in known if each.tag in ("extends", "implements")]
        found = [since for since in above if since is not None]
        return max(of_class, min(found)) if found else None


def version(text):
    return int(text.split(".")[0])


class Class:
    """A class file: what each of its methods refers to, and which version it says that it is for."""

    def __init__(self, data):
        self.data, self.at = data, 8
        self.pool = self.read_pool()
        self.take(">H")
        self.name, above, count = (self.take(">H") for _ in range(3))
        self.name = self.class_at(self.name)
        self.above = [self.class_at(each) for each in [above, *(self.take(">H") for _ in range(count))] if each]
        self.skip_members()
        self.methods = [self.read_method() for _ in range(self.take(">H"))]
        attributes = self.attributes()
        self.target = self.target_in(attributes)
        self.handles = self.read_handles(attributes)

    def take(self, form):
        values = struct.unpack_from(form, self.data, self.at)
        self.at += struct.calcsize(form)
        return values[0] if len(values) == 1 else values

    def read_pool(self):
        pool, count = {}, self.take(">H")
        number = 1
        while number < count:
            tag = self.take(">B")
            if tag == 1:
                size = self.take(">H")
                pool[number] = self.data[self.at : self.at + size].decode("utf-8", "replace")
                self.at += size
            elif tag in (3, 4):
                pool[number] = self.take(">i" if tag == 3 else ">f")
            elif tag in (5, 6):
                pool[number] = self.take(">q")
                number += 1
            elif tag in (7, 8, 16, 19, 20):
                pool[number] = (tag, self.take(">H"))
            elif tag == 15:
                pool[number] = (tag, *self.take(">BH"))
            else:
                pool[number] = (tag, *self.take(">HH"))
            number += 1
        return pool

    def class_at(self, number):
        return self.pool[self.pool[number][1]]

    def reference(self, number):
        """The class, and the member with its type as the table has it."""
        entry = self.pool[number]
        if not isinstance(entry, tuple):
            return None
        if entry[0] == 7:
            return (self.class_at(number).lstrip("[").removeprefix("L").removesuffix(";"), None)
        if entry[0] in (9, 10, 11):
            _, name, kind = self.pool[entry[2]]
            return (self.class_at(entry[1]), self.pool[name] + ("" if entry[0] == 9 else self.pool[kind]))
        return ("", entry[1]) if entry[0] == 18 else None

    def attributes(self):
        found = {}
        for _ in range(self.take(">H")):
            name, size = self.take(">HI")
            found[self.pool[name]] = self.data[self.at : self.at + size]
            self.at += size
        return found

    def skip_members(self):
        for _ in range(self.take(">H")):
            self.take(">HHH")
            self.attributes()

    def read_method(self):
        _, name, kind = self.take(">HHH")
        attributes = self.attributes()
        code = attributes.get("Code", b"")
        size = struct.unpack_from(">I", code, 4)[0] if code else 0
        references = list(self.references(code[8 : 8 + size]))
        return self.pool[name], self.pool[kind], self.target_in(attributes), references

    def references(self, code):
        at = 0
        while at < len(code):
            step, operands = code[at], OPERANDS.get(code[at], 0)
            if step in (170, 171):
                start = (at + 4) & ~3
                least, most = struct.unpack_from(">ii", code, start + 4)
                at = start + (12 + 4 * (most - least + 1) if step == 170 else 8 + 8 * least)
                continue
            if step == 196:
                at += 6 if code[at + 1] == 132 else 4
                continue
            if step in WITH_REFERENCE:
                number = code[at + 1] if step == 18 else struct.unpack_from(">H", code, at + 1)[0]
                if found := self.reference(number):
                    yield found
            at += 1 + operands

    def target_in(self, attributes):
        notes = attributes.get("RuntimeInvisibleAnnotations", b"")
        for at in range(2, len(notes) - 8):
            kind, count, _, tag, value = struct.unpack_from(">HHHBH", notes, at)
            if count == 1 and tag == ord("I") and self.pool.get(kind) == "Landroid/annotation/TargetApi;":
                return self.pool[value]
        return 0

    def read_handles(self, attributes):
        data, at, handles = attributes.get("BootstrapMethods", b"\0\0"), 2, []
        for _ in range(struct.unpack_from(">H", data)[0]):
            count = struct.unpack_from(">H", data, at + 2)[0]
            given = struct.unpack_from(f">{count}H", data, at + 4)
            entries = [self.pool[each] for each in given]
            handles.append([self.reference(each[2]) for each in entries if isinstance(each, tuple) and each[0] == 15])
            at += 4 + 2 * count
        return handles


def outer(name):
    parts = name.split("$")
    return ["$".join(parts[:count]) for count in range(len(parts), 0, -1)]


def newer(classes, table, least):
    """Yields the class, the method and what it calls, with the version that has it first."""
    by_name = {each.name: each for each in classes}
    for each in classes:
        of_class = max(by_name[name].target for name in outer(each.name) if name in by_name)
        for above in each.above:
            if (since := table.since(above) or 0) > max(least, of_class):
                yield each.name, "", above, since
        questions = {VERSION} | {
            (each.name, name + kind)
            for name, kind, _, references in each.methods
            if kind.endswith(")Z") and VERSION in references
        }
        asked, targets, calls = set(), {}, []
        for name, _, target, references in each.methods:
            name = re.sub(r"^lambda\$(.*)\$\d+$", r"\1", name)
            targets[name] = max(target, targets.get(name, 0))
            if questions.intersection(references):
                asked.add(name)
            for owner, member in references:
                calls += [(name, call) for call in (each.handles[member] if owner == "" else [(owner, member)])]
        for name, (owner, member) in dict.fromkeys(calls):
            since = table.since(owner, member) or 0
            if since > max(least, of_class, targets[name]) and name not in asked:
                yield each.name, name, f"{owner}.{member}" if member else owner, since


def main():
    table, least = Table(sys.argv[1]), oldest()
    classes = [Class(file.read_bytes()) for file in sorted(pathlib.Path(sys.argv[2]).rglob("*.class"))]
    found = list(newer(classes, table, least))
    for name, method, call, since in found:
        place = f"{name.replace('/', '.')}{'.' if method else ''}{method}"
        print(f"{place}: {call.split('(')[0].replace('/', '.')} is there since API {since}")
    if found:
        sys.exit(
            f"{len(found)} calls that end the app on Android with API {least}: ask for `Build.VERSION.SDK_INT` in the "
            "same method, or say `@TargetApi` if whoever calls it has asked"
        )


if __name__ == "__main__":
    main()
