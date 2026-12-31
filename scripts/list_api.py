"""Writes docs/API.md, the public API with a line for each function, from the sources. What each topic
begins with is in docs/TOPICS.md.

    python3 scripts/list_api.py            writes it
    python3 scripts/list_api.py --check    fails if it is not as the sources are
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = ROOT / "docs/API.md"
FIRST_LINES = ROOT / "docs/TOPICS.md"

INTRODUCTION = """# The public API

Every public function of Aratu, with what it does. `scripts/list_api.py` makes this file from the
sources. `aratu docs` prints a part of it by the word that begins its heading.

- `~f32` is a value that may change: an `f32`, a signal or a memo of one, or a closure that returns
  one, as in `.width(200.0)` and `.width(move || size.get())`. The closure runs again when a signal
  that it reads changes.
- `~text` is a `&str`, a `String`, a number or an `Option` of one, and may change in the same ways:
  `text("Hi")`, `text(count)`, `text(move || format!("{} left", count.get()))`.
- A method that returns nothing here returns what it is called on, to go on with, as in
  `column().gap(8.0).child(text("Hi"))`.
- The traits of a type are at the end of its line, as `Copy + Ord + Hash + Serialize`, without those that come
  with them: what is `Copy` is `Clone`, what is `Ord` is `Eq`, and what is `Serialize` is `Deserialize`.
- `use aratu::prelude::*;` is for all files of an app: it has what is in `aratu`, the controls of
  `aratu::components`, and `persisted`. The rest is in the module that a heading names. Some modules
  need a feature of `aratu` in `Cargo.toml`.
"""

# Each part: its word, what it is about, and what it has: public names, and files of `aratu-ui` whose
# methods of `Element` belong there.
CORE = [
    ("elements", "What a screen is made of", "element.rs Element column row text rich span Span icon image canvas native show overlay content.rs"),
    ("layout", "Sizes, room and places", "layout.rs edges.rs Align Justify Side Length Insets"),
    ("texts", "Fonts, lines and icons", "texts.rs TextAlign Weight FontFamily Icon"),
    ("colors", "Backgrounds, borders, shadows and images", "decoration.rs media.rs live_drawing.rs Rgba light_dark Gradient ColorStop Shadow Corners ImageSource ImageState preload_image Fit Material MaterialKind GlassGroup"),
    ("gestures", "Taps, drags, pinches and fingers", "handlers.rs pressed.rs disabled.rs zoom.rs TapPosition PanAxis Pan PanPhase Pinch InnerDrag Touch TouchHolder TouchPhase HitTest haptic Haptic"),
    ("lists", "Scrolling, lists and one child for each item", "scroll horizontal_scroll list list_of measured_list variable_list section_list Section SectionRow one_of lists.rs reorder.rs Board Slot Anchor KeyboardDismiss scroll_to scroll_to_top fling"),
    ("fields", "Texts to write in, and the keyboard", "text_input text_area fields.rs Autofill Keyboard Capitalize ReturnKey Selection show_keyboard hide_keyboard"),
    ("values", "Signals, and what follows them", "signal Signal binding memo Memo effect saved batch untrack unowned provide context on_cleanup scope Scope"),
    ("screens", "Going from screen to screen, and back", "stack Stack StackTransition on_back go_back has_way_back tabs back_look.rs BackLook BackGesture ScreenLook BackEdge BackPreview"),
    ("animation", "Movement, and how things enter and leave", "motion.rs transition.rs Transition spring sprung spring_from animate repeat stop_animation Animation End Pace Spring Curve"),
    ("async", "Futures, other threads and time", "spawn Task resumable Resumable step sleep Sleep settled background Background work_guard WorkGuard listen Sender reply Reply ReplySender FirstAnswer after Timer now"),
    ("languages", "The words of an app in several languages", "words languages direction.rs is_right_to_left"),
    ("dates", "Days, times, numbers and money as the user writes them", "Date Time Moment number percent money local_time LocalTime time_zone locale Locale"),
    ("net", "Servers and sockets: `fetch`, and the rest in `aratu::net`", "fetch is_online net.rs"),
    ("device", "Its settings, its edges and the life of the app", "app_state AppState on_resume appearance Appearance set_appearance safe_area system_bars hide_system_bars window_safe_area provide_safe_area window_size display_scale text_scale prefers_reduced_motion prefers_bold_text prefers_more_contrast prefers_reduced_transparency Preferences"),
    ("links", "Addresses that open the app", "on_link"),
    ("accessibility", "What a screen reader says, which is also how tests find things", "access.rs Role announce is_screen_reader_on"),
    ("tests", "The app without a window, driven as by a person", "Headless BarIcons FrameWork Access AccessState AccessScroll Key Modifiers Replay Difference SessionEvent record_session end_session from_outside is_taped"),
    ("canvas", "Drawing by hand, in `aratu::canvas`", "canvas.rs"),
    ("images", "Images in memory and their files, and pictures of elements, in `aratu::images`", "Image images.rs"),
    ("nodes", "Elements that are changed by hand", "node.rs Node Template element_ref ElementRef Rect"),
    ("arrange", "Layouts by rules of your own, in `aratu::arrange`", "arrange.rs"),
    ("start", "Starting the app", "main run run_with Config Error Backend Report FrameSample Tick last_frame_time"),
    ("around", "An app in Swift, Java or Kotlin that shows this one as a screen of its own", "given answer"),
]
COMPONENTS = [
    (
        "components",
        "Ready-made controls, with one theme",
        "page Page nav_bar NavBar tab_view TabView button icon_button round_button paste_button Button ButtonKind PasteButton title heading body caption card separator list_row ListRow avatar Avatar badge badge_dot Badge swipeable swipe_action Swipeable SwipeAction refreshable Refreshable empty_state error_state loading_state EmptyState text_field multiline_text_field search_field TextField number_field NumberField masked_field masked form Form switch Switch checkbox Checkbox radio_group RadioGroup segmented Segmented slider Slider stepper Stepper wheel Wheel calendar calendar_view Calendar DayLook time_picker dialog Dialog sheet Sheet SheetLook menu Menu menu_item MenuItem context_menu toast Toast progress_bar spinner Theme Colors set_theme theme",
    ),
]
FEATURES = [
    ("system", "Values on the disk, secrets, links, sharing, photos, files and the clipboard"),
    ("notifications", "Notifications that the app shows"),
    ("push", "Notifications that a server sends"),
    ("refresh", "What the app does while nobody sees it"),
    ("widgets", "What the app shows on the home screen of a phone"),
    ("updates", "What changed in the code of the app, without a store"),
    ("camera", "Photos and a live preview"),
    ("codes", "QR codes and bar codes, shown and read"),
    ("location", "Where the phone is, and how far one place is from another"),
    ("maps", "A map of tiles, with pins, ways and zones"),
    ("charts", "Charts of lines, areas, bars and parts"),
    ("lottie", "Animations of Lottie files"),
    ("writing", "Texts with styles, and the field in which they are written"),
    ("media", "Sounds and films"),
    ("microphone", "What the user says, recorded into a file"),
    ("pdf", "PDF documents, shown and read"),
    ("transfers", "Files that come and go while the app is out of sight, and after it has ended"),
    ("auth", "Signing in with the browser"),
    ("biometrics", "The face, the finger or the code of who holds the phone"),
    ("web", "Web pages as elements"),
    ("explorer", "What is wrong with an app, found by using it, for a test"),
]
# Modules of `aratu` that are only there on one system.
OF_ONE_SYSTEM = [("android", "On Android: Java of your own and of SDKs, called from Rust")]
MODULES = {"net.rs", "canvas.rs", "images.rs", "arrange.rs"}
BEHIND = ["reactive", "scene", "layout", "shell", "text", "fonts", "net", "image", "vector", "geo"]
# What is public for the crates of the framework, or for other languages.
UNSHOWN = {"DateError", "Amount", "code_version", "reload", "inspect", "Inspected", "android_main", "NativeView", "IntoProp", "IntoState", "IntoText", "Words", "Count", "Fixed", "FromSignal", "Reactive", "StyleRef", "LiveParams", "Ignorable", "MayBeIgnored", "IntoItems", "IntoPace", "Items", "Along", "Measured", "Spot"}
UNSHOWN_METHODS = {
    "Signal": "id from_id readers direct_readers",
    "Memo": "id from_id",
    "Scope": "id from_id freeze",
    "Node": "id from_id",
    "Corners": "bits",
    "Gradient": "stops along is_opaque strongest style mirrored",
    "Image": "shared shared_pixels address byte_len is_held_elsewhere",
}
# Said of each control in the sources, and once at the top of its topic.
OF_ALL_CONTROLS = re.compile(r"^[^.]* being described\. (It becomes|They become) an element when (it is|they are) given to a parent\.")

ITEM = re.compile(r"(?:pub (?:(?:const|async|unsafe) )*(fn|struct|enum|trait|type|const|static)|(macro)_rules!) (\w+)")
METHOD = re.compile(r"    pub (?:const |async )*fn (\w+)")
RULE = re.compile(r"    fn (\w+)")
CONSTANT = re.compile(r"    pub const (\w+):")
MADE = re.compile(r'^    ([A-Z][A-Z_]*)(?: [a-z]+)? "', re.M)
IMPL = re.compile(r"impl(?:<.*?>)? (?!.* for )(\w+)")
IMPL_OF_TRAIT = re.compile(r"^impl(?:<.*?>)? (?:\w+::)*(\w+)(?:<.*?>)? for (\w+)", re.M)
DERIVED = re.compile(r"#\[derive\((.*)\)\]")
KEPT_AS_TEXT = re.compile(r"^kept_as_text!\((.*)\);", re.M)
# What an app wants to know of a type, each with those that come with it and are not told.
TRAITS = {"Copy": "Clone", "Clone": "", "Default": "", "Ord": "PartialOrd Eq PartialEq", "PartialOrd": "PartialEq", "Eq": "PartialEq", "PartialEq": "", "Hash": "", "Display": "", "FromStr": "", "Serialize": ""}
USE = re.compile(r"^pub use ([^;{]*)(?:\{([^}]*)\})?;", re.M)
HIDDEN_USE = re.compile(r"#\[doc\(hidden\)\]\n(#\[.*\]\n)?pub use [^;]*;")


class Crate:
    def __init__(self, name):
        self.folder = ROOT / "crates" / f"aratu-{name}".rstrip("-") / "src"
        self.files, self.items, self.methods, self.constants, self.traits = {}, {}, {}, {}, {}
        for path in sorted(self.folder.rglob("*.rs")):
            if "tests" not in path.parts and path.name != "tests.rs":
                self.files[path] = path.read_text().split("\n#[cfg(test)]\nmod tests {")[0].split("\n")
                self.read(path)

    def read(self, path):
        text = "\n".join(self.files[path])
        kept = [("Serialize", name) for names in KEPT_AS_TEXT.findall(text) for name in names.split(", ")]
        for trait, name in IMPL_OF_TRAIT.findall(text) + kept:
            self.traits.setdefault(name, set()).add(trait)
        owner = None
        for at, line in enumerate(self.files[path]):
            if found := ITEM.match(line):
                self.items.setdefault(found[3], (found[1] or found[2], path, at))
            if found := IMPL.match(line):
                owner = found[1]
            elif line == "}":
                owner = None
            elif owner and (found := METHOD.match(line)):
                if found[1] not in UNSHOWN_METHODS.get(owner, "").split():
                    self.methods.setdefault(owner, []).append((path, at))
            elif owner and (found := CONSTANT.match(line)):
                self.constants.setdefault(owner, []).append(found[1])

    def doc(self, path, at):
        """What is said of a declaration, or None if it is hidden."""
        lines, first = self.files[path], at - 1
        while lines[first].strip().startswith(("#[", ")]", "///")) or lines[first].strip().endswith('",'):
            first -= 1
        block = [line.strip() for line in lines[first + 1 : at]]
        if any(line.startswith(("#[doc(hidden)]", "#[cfg(test)]")) for line in block):
            return None
        said = " ".join(line[3:].strip() for line in block if line.startswith("///"))
        return OF_ALL_CONTROLS.sub("", said.split(" ```")[0]).strip()

    def is_what(self, name, path, at):
        """The traits of a type, as `Copy + Hash`."""
        above = "\n".join(self.files[path][max(at - 12, 0) : at]).rsplit("\n\n", 1)[-1]
        derived = {trait.strip().split("::")[-1] for traits in DERIVED.findall(above) for trait in traits.split(",")}
        has = (derived | self.traits.get(name, set())) & TRAITS.keys()
        come_along = {other for trait in has for other in TRAITS[trait].split()}
        return " + ".join(trait for trait in TRAITS if trait in has - come_along)

    def signature(self, path, at):
        text = []
        for line in self.files[path][at:]:
            text.append(line.strip())
            if line.rstrip().endswith(("{", ";")):
                return simplified(" ".join(text))

    def rules(self, path, at):
        """The functions of a trait, each with whether it has a default."""
        for number, line in enumerate(self.files[path][at + 1 :], at + 1):
            if line == "}":
                return
            if RULE.match(line):
                last = next(one for one in self.files[path][number:] if one.endswith(("{", ";")))
                yield number, last.endswith("{")

    def parts(self, path, at):
        """The public fields of a struct, or the variants of an enum."""
        lines, is_enum, depth = self.files[path], self.files[path][at].startswith("pub enum"), 0
        for number, line in enumerate(lines[at + 1 :] if lines[at].endswith("{") else [], at + 1):
            if line == "}":
                return
            code = line.strip()
            is_part = re.match(r"[A-Z]", code) if is_enum else code.startswith("pub ")
            if depth == 0 and is_part and self.doc(path, number) is not None:
                yield re.sub(r"#\[\w+\] ", "", code.removeprefix("pub ")).rstrip(",{ ")
            depth += code.count("{") - code.count("}")


def with_bounds(text):
    """A signature with what its `where` asks of a type beside the first name of the type."""
    text, _, asked = text.partition(" where ")
    left = []
    for bound in re.split(r", (?=\w+: )", asked.rstrip(", ")) if asked else []:
        name = bound.split(":")[0]
        declared = re.compile(rf"^((?:async )?\w+<(?:[^<>]*, )?){name}(?=[,>])")
        text, count = declared.subn(lambda found: found[1] + bound, text)
        left += [] if count else [bound]
    return text + (f" where {', '.join(left)}" if left else "")


def simplified(signature):
    text = re.sub(r"\s+", " ", signature).rstrip("{; ")
    text = re.sub(r"^pub (const |async |unsafe )*fn ", lambda found: "async " if "async" in found[0] else "", text)
    text = with_bounds(text)
    text = re.sub(r"impl IntoProp< ?(.*?), \w*Kind>", r"~\1", text)
    text = text.replace("impl IntoText<Kind>", "~text").replace("impl IntoState<T, Kind>", "~T")
    text = re.sub(r"impl IntoItems<(\w+), \w*Kind>", r"~Vec<\1>", text)
    text = text.replace("impl IntoPace", "f32 | Duration | (f32, Curve) | Spring")
    text = text.replace("impl IntoNumberRange<V::Number, Kind>", "~RangeInclusive<V::Number>")
    text = text.replace("<P: Pair>", "").replace("impl IntoIterator<Item = P>", "[(name, value)]")
    text = re.sub(r"\bPoint\b", "[f32; 2]", text)
    if "<W: Words>" in text:
        text = text.replace("<W: Words>", "").replace("Option<W>", "Option<text>")
    if "R: Ignorable" in text:
        text = re.sub(r"(, )?R: Ignorable| -> R\b", "", text).replace("<>", "")
    text = re.sub(r"<(\w*Kind(, )?)+>|, \w*Kind(?=>)", "", text)
    text = re.sub(r",? \)", ")", text.replace("( ", "("))
    text = text.replace(" + 'static", "").replace(": 'static", "").replace(" -> Self", "").replace("(mut ", "(")
    return text.replace(", mut ", ", ").strip()


def uses(lines):
    """What a file makes public of others: the name, the name it has there, and the crate, if another."""
    for path, inside in USE.findall(HIDDEN_USE.sub("", "\n".join(lines))):
        crate = re.match(r"aratu_(\w+)::", path)
        names = inside.split(",") if inside else [path.split("::")[-1]]
        for name in sorted(names, key=lambda name: name.strip()[:1].isupper()):
            name, _, shown = name.strip().partition(" as ")
            if name and name != "*":
                yield shown or name, name, crate[1] if crate else None


class Reader:
    def __init__(self, name, others):
        self.own = Crate(name)
        self.others = others
        self.public = {shown: (name, crate) for shown, name, crate in uses(self.own.files[self.own.folder / "lib.rs"])}

    def find(self, shown, public):
        name, crate = public.get(shown, (shown, None))
        homes = [self.others[crate]] if crate in self.others else [self.own, *self.others.values()]
        home = next((home for home in homes if name in home.items), None)
        if home is None:
            home = next((home for home in self.others.values() if name in home.items), None)
        if home is None:
            sys.exit(f"nothing public is called {shown}")
        return home, name

    def entry(self, home, name, path, at, owner=None):
        doc = home.doc(path, at)
        if doc is None:
            return []
        signature = home.signature(path, at)
        if owner:
            of_value = re.sub(r"\((&?(mut )?)?self(, )?", "(", signature, count=1)
            prefix = "async " if of_value.startswith("async ") else ""
            of_value = of_value.removeprefix("async ")
            signature = f"{prefix}.{of_value}" if "self" in signature.split(")")[0] else f"{prefix}{owner}::{of_value}"
        return [f"- `{signature}`" + (f": {doc}" if doc else "")]

    def lines_of(self, shown, public):
        home, name = self.find(shown, public)
        kind, path, at = home.items[name]
        if kind == "fn":
            return self.entry(home, name, path, at)
        doc = home.doc(path, at)
        if doc is not None and kind == "macro":
            return [f"- `{shown}!`: {doc}"]
        if doc is not None and kind == "trait":
            rules = [
                f"- `{home.signature(path, number)}{' { … }' if has_default else ';'}`: {home.doc(path, number)}"
                for number, has_default in home.rules(path, at)
            ]
            return [f"- `trait {shown}`: {doc}", *rules]
        if doc is None or kind not in ("struct", "enum"):
            return []
        parts = ", ".join(home.parts(path, at))
        is_what = f"`{told}`" if (told := home.is_what(name, path, at)) else ""
        said = " ".join(part for part in (doc, is_what) if part)
        lines = [f"- `{kind} {shown}{f' {{ {parts} }}' if parts else ''}`" + (f": {said}" if said else "")]
        if constants := home.constants.get(name):
            lines.append(f"- `{shown}::{{{', '.join(constants)}}}`")
        if name != "Element":
            lines += [line for place, number in home.methods.get(name, []) for line in self.entry(home, name, place, number, shown)]
        return lines

    def lines_of_file(self, name):
        if name in MODULES:
            path = self.own.folder / name
            public = {shown: (name, crate) for shown, name, crate in uses(self.own.files[path])}
            names = [name for name, (_, file, _) in self.own.items.items() if file == path] + list(public)
            wanted = [name for name in dict.fromkeys(names) if name not in ("canvas", "fetch", *UNSHOWN)]
            return [line for name in wanted for line in self.lines_of(name, public)]
        places = [place for place in self.own.methods["Element"] if place[0].name == name]
        return [line for path, at in places for line in self.entry(self.own, "Element", path, at, "Element")]

    def lines_of_modules(self):
        """What is in the public modules, such as `theme::accent` and `icons::STAR`."""
        lines = []
        for module in re.findall(r"^pub mod (\w+);", "\n".join(self.own.files[self.own.folder / "lib.rs"]), re.M):
            path = self.own.folder / f"{module}.rs"
            for name, (kind, file, _) in self.own.items.items():
                if file == path and kind == "fn" and name not in self.public:
                    lines += [line.replace("- `", f"- `{module}::", 1) for line in self.lines_of(name, {})]
            about = self.own.files[path][0].removeprefix("//! ")
            if constants := MADE.findall("\n".join(self.own.files[path])):
                lines.append(f"- `{module}::{{{', '.join(constants)}}}`: {about}")
        return lines

    def missing(self):
        placed = {one for _, _, what in CORE for one in what.split()}
        files = {path.name for path, _ in self.own.methods["Element"]} - {"drafts.rs", "element_ref.rs"}
        return sorted((set(self.public) | files) - placed - UNSHOWN)


def first_lines():
    sections = FIRST_LINES.read_text().split("\n## ")[1:]
    return {word: lines.strip() for word, lines in (section.split("\n", 1) for section in sections)}


def named(names, places):
    """The names of a crate that a topic has, in the order of the topic, if none is left out."""
    if missing := sorted(set(names) - {name for _, _, what in places for name in what.split()}):
        sys.exit(f"in no part of scripts/list_api.py: {' '.join(missing)}")
    return [(word, about, what.split()) for word, about, what in places]


def written():
    others = {name: Crate(name) for name in BEHIND}
    core = Reader("ui", {**others, "facade": Crate("")})
    if missing := core.missing():
        sys.exit(f"in no part of scripts/list_api.py: {' '.join(missing)}")
    topics = []
    for word, about, what in CORE:
        lines = [core.lines_of_file(one) if one.endswith(".rs") else core.lines_of(one, core.public) for one in what.split()]
        topics.append((word, about, [line for some in lines for line in some]))
    ui = {"ui": core.own, **others}
    components = Reader("components", ui)
    if both := core.public.keys() & components.public.keys():
        sys.exit(f"of two crates, and so not in the prelude: {' '.join(sorted(both))}")
    for word, about, names in named(components.public, COMPONENTS):
        lines = [line for name in names for line in components.lines_of(name, components.public)]
        lines += components.lines_of_modules() if word == "components" else []
        topics.append((word, f"{about}, in `aratu::components`, with the feature `components`", lines))
    system = Crate("system")
    for word, about in FEATURES:
        reader = Reader(word, {**ui, "system": system})
        root = reader.own.folder / "lib.rs"
        names = [name for name, (_, path, _) in reader.own.items.items() if path == root] + list(reader.public)
        shown = [name for name in dict.fromkeys(names) if name not in UNSHOWN]
        lines = [line for name in shown for line in reader.lines_of(name, reader.public)] + reader.lines_of_modules()
        topics.append((word, f"{about}, in `aratu::{word}`, with the feature `{word}`", lines))
    for word, about in OF_ONE_SYSTEM:
        reader = Reader("", {**ui, word: Crate(word)})
        public = {shown: (name, crate) for shown, name, crate in uses(reader.own.files[reader.own.folder / f"{word}.rs"])}
        lines = [line for name in public for line in reader.lines_of(name, public)]
        topics.append((word, f"{about}, in `aratu::{word}`", lines))
    first = first_lines()
    if first.keys() != {word for word, _, _ in topics}:
        sys.exit(f"docs/TOPICS.md has other topics: {' '.join(first.keys() ^ {word for word, _, _ in topics})}")
    parts = [f"## {word}: {about}\n\n{first[word]}\n\n" + "\n".join(lines) for word, about, lines in topics]
    return "\n\n".join([INTRODUCTION.rstrip(), *parts]) + "\n"


def main():
    text = written()
    if "--check" not in sys.argv:
        TARGET.write_text(text)
    elif TARGET.read_text() != text:
        sys.exit("docs/API.md is not as the sources are: run python3 scripts/list_api.py")


if __name__ == "__main__":
    main()
