"""Refuses what docs/contributing/structure.md and comments.md do not allow and clippy cannot see."""

import pathlib
import re
import subprocess
import sys

MOST_LINES = 800
MOST_DOC_LINES = 2
LINES_PER_WHY = 100

DECLARES = re.compile(
    r"(pub(\([^)]*\))? )?(default |const |async |unsafe |extern \"[^\"]*\" )*"
    r"(fn|struct|enum|union|trait|type|const|static|mod|impl|use|macro_rules!|extern)\b"
)
TYPE = re.compile(r"\s*(pub(\([^)]*\))? )?(struct|enum|union|trait) (\w+)")
IMPL = re.compile(r"(unsafe )?impl(<.*?>)? (.* for )?&?(\w+::)*(?P<type>\w+)")
HEARS_THE_SYSTEM = re.compile(r"crates/aratu-(auth|biometrics|camera|location|media|notifications|push|refresh|system|updates|web)/src/")
HEARS_WITHOUT_A_NAME = re.compile(r"\b(listen|reply)\(")
LINKS = re.compile(r'#\[link\(name = "(\w+)", kind = "framework"\)\]')
# UIKit and AppKit bring the others along, but for `BackgroundTasks`, which has to be there as an app opens.
LINKED = set("AppKit AVFoundation BackgroundTasks CoreText ImageIO Network Security UIKit UserNotifications".split())
JAVA_DECLARES = re.compile(r"(@\w+|public|protected|private|static|final|abstract|class|interface|enum|[\w<>\[\], .?]+ \w+ ?(\(|=|;))")


def sources():
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "*.rs", "*.java"], capture_output=True, text=True, check=True)
    return [pathlib.Path(name) for name in listed.stdout.splitlines() if pathlib.Path(name).exists()]


def crate_of(path):
    parts = path.parts
    return "/".join(parts[: parts.index("src")]) if "src" in parts else str(path.parent)


def visibility(text):
    """The visibility each type of a file is declared with."""
    return {m[4]: m[1] or "" for m in map(TYPE.match, text.split("\n")) if m}


def prose_lines(doc):
    """The lines of a doc comment before its example, if it has one."""
    text = [line.strip().removeprefix("///").strip() for line in doc]
    example = next((at for at, line in enumerate(text) if line.startswith("```")), len(text))
    return sum(1 for line in text[:example] if line)


def after_attributes(lines, at):
    """The first line after the attributes that begin at a line, however many lines each has."""
    while at < len(lines) and lines[at].strip().startswith(("#[", "#![")):
        while not lines[at].rstrip().endswith("]"):
            at += 1
        at += 1
    return at


def check_rust(path, lines, types):
    owner = None
    whys = 0
    at = 0
    while at < len(lines):
        line = lines[at]
        code = line.strip()
        if line and not line[0].isspace():
            block = IMPL.match(line)
            trait = re.match(r"pub (unsafe )?trait \w+", line)
            if block:
                shown = types.get(block["type"], "pub ")
                owner = "private" if shown != "pub " or block[3] else "public"
            elif trait:
                owner = "trait"
            elif re.match(r"pub enum \w+", line):
                owner = "enum"
            elif not code.startswith(("//", "#", "}", ")")):
                owner = None
        if not code.startswith("//") or code.startswith("//!"):
            at += 1
            continue
        start = at
        while at < len(lines) and lines[at].strip().startswith(code[:3] if code.startswith("///") else "//"):
            at += 1
        after = after_attributes(lines, at)
        declared = lines[after].strip() if after < len(lines) else ""
        where = f"{path}:{start + 1}"
        if code.startswith("///"):
            inside = line[0].isspace()
            is_public = declared.startswith("pub ") and not (inside and owner == "private")
            is_public |= inside and owner == "trait" and DECLARES.match(declared) is not None
            is_public |= inside and owner == "enum"
            is_public |= declared.startswith("macro_rules!") and any("macro_export" in l for l in lines[at:after])
            if not is_public:
                yield where, "doc comment on a private item", declared
            elif prose_lines(lines[start:at]) > MOST_DOC_LINES:
                yield where, "doc comment of more than two lines", declared
        elif not code.startswith("// SAFETY:"):
            whys += 1
            if not DECLARES.match(declared):
                yield where, "comment inside the code", code
    if whys > max(2, len(lines) // LINES_PER_WHY):
        yield str(path), f"{whys} comments that explain why", "say it with names, a test or an ADR"


def check_java(path, lines):
    whys = 0
    for at, line in enumerate(lines):
        code = line.strip()
        if code.startswith("/**"):
            end = next(n for n in range(at, len(lines)) if "*/" in lines[n])
            declared = next((l.strip() for l in lines[end + 1 :] if l.strip() and not l.strip().startswith("@")), "")
            is_member = line[0].isspace()
            if is_member and not declared.startswith("public "):
                yield f"{path}:{at + 1}", "doc comment on a private item", declared
        elif code.startswith("//"):
            whys += not lines[at - 1].strip().startswith("//")
            following = next((l.strip() for l in lines[at + 1 :] if l.strip() and not l.strip().startswith("//")), "")
            if not JAVA_DECLARES.match(following):
                yield f"{path}:{at + 1}", "comment inside the code", code
    if whys > max(2, len(lines) // LINES_PER_WHY):
        yield str(path), f"{whys} comments that explain why", "say it with names, a test or an ADR"


def check_modules(path, lines):
    for at, line in enumerate(lines):
        if re.match(r"\s*pub\(in ", line):
            yield f"{path}:{at + 1}", "pub(in path)", line.strip()
        if re.match(r"pub\((crate|super)\) use ", line):
            yield f"{path}:{at + 1}", "re-export inside a crate", line.strip()


def check_doors(path, lines):
    """What the system tells an app has a name, by which a session that is played again has it too."""
    for at, line in enumerate(lines):
        if HEARS_THE_SYSTEM.match(str(path)) and HEARS_WITHOUT_A_NAME.search(line):
            yield f"{path}:{at + 1}", "no session has this: use `listen_outside` or `ask_outside`", line.strip()


def check_links(path, lines):
    """The system loads what an app is linked to before the first line of the app, used or not."""
    for at, line in enumerate(lines):
        link = LINKS.search(line)
        if link and link[1] not in LINKED and "/src/" in str(path):
            yield f"{path}:{at + 1}", "each app would open later: use `load_system_framework`", line.strip()


def main():
    chosen = sys.argv[1:]
    paths = [p for p in sources() if not chosen or any(str(p).startswith(c) for c in chosen)]
    texts = {path: path.read_text() for path in paths}
    types = {}
    for path, text in texts.items():
        if path.suffix == ".rs":
            types.setdefault(crate_of(path), {}).update(visibility(text))
    found = []
    for path, text in texts.items():
        lines = text.split("\n")
        if len(lines) > MOST_LINES + 1:
            found.append((str(path), f"{len(lines) - 1} lines, more than {MOST_LINES}", "split it by subject"))
        if path.suffix == ".java":
            found.extend(check_java(path, lines))
        else:
            own = visibility("\n".join(lines))
            found.extend(check_rust(path, lines, {**types[crate_of(path)], **own}))
            found.extend(check_modules(path, lines))
            found.extend(check_doors(path, lines))
            found.extend(check_links(path, lines))
    for where, problem, what in found:
        print(f"{where}: {problem}: {what}")
    if found:
        sys.exit(f"{len(found)} problems, by docs/contributing/structure.md and docs/contributing/comments.md")


if __name__ == "__main__":
    main()
