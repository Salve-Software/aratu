"""make.py <folder>: writes the Lottie files that the tests read and measure, drawn by numbers: a check mark, a
ring that loads, a boat that waits, and a harbor of 63 layers."""
import json, math, pathlib, sys

LINEAR, SMOOTH, OUT = (0, 0, 1, 1), (0.42, 0, 0.58, 1), (0.16, 1, 0.3, 1)

def still(value):
    return {"a": 0, "k": value}

def keys(*moments, ease=SMOOTH):
    """`(time, value)` for each; a third part is the ease from there on, or "hold"."""
    made = []
    for at, (time, value, *own) in enumerate(moments):
        curve = own[0] if own else ease
        key = {"t": time, "s": value if isinstance(value, list) else [value]}
        if at + 1 < len(moments):
            if curve == "hold":
                key["h"] = 1
            else:
                key.update(o={"x": [curve[0]], "y": [curve[1]]}, i={"x": [curve[2]], "y": [curve[3]]})
        made.append(key)
    return {"a": 1, "k": made}

def prop(value):
    return value if isinstance(value, dict) else still(value)

def motion(p=(0, 0), a=(0, 0), s=(100, 100), r=0, o=100):
    return {name: prop(list(value) if isinstance(value, tuple) else value) for name, value in dict(p=p, a=a, s=s, r=r, o=o).items()}

def path(points, closed=True, smooth=0.0):
    count, into, out = len(points), [], []
    for at, point in enumerate(points):
        if smooth and (closed or 0 < at < count - 1):
            before, after = points[at - 1], points[(at + 1) % count]
            way = [(after[side] - before[side]) * smooth for side in (0, 1)]
        else:
            way = [0, 0]
        into.append([round(-side, 2) for side in way]); out.append([round(side, 2) for side in way])
    return {"i": into, "o": out, "v": [[round(side, 2) for side in point] for point in points], "c": closed}

def shape(points, closed=True, smooth=0.0):
    return {"ty": "sh", "ks": still(path(points, closed, smooth))}

def morph(*moments, ease=SMOOTH):
    return {"ty": "sh", "ks": keys(*[(time, [form]) for time, form in moments], ease=ease)}

def ellipse(center, size):
    return {"ty": "el", "p": prop(list(center)), "s": size if isinstance(size, dict) else still(list(size))}

def rect(center, size, radius=0):
    return {"ty": "rc", "p": still(list(center)), "s": still(list(size)), "r": still(radius)}

def color(digits):
    return [round(int(digits[at:at + 2], 16) / 255, 4) for at in (0, 2, 4)] + [1]

def fill(digits, o=100):
    return {"ty": "fl", "nm": "Fill", "c": still(color(digits)), "o": prop(o), "r": 1}

def stroke(digits, w, o=100):
    return {"ty": "st", "nm": "Stroke", "c": still(color(digits)), "o": prop(o), "w": prop(w), "lc": 2, "lj": 2}

def gradient(first, last, start, end, radial=False, fades=False):
    stops = [0, *color(first)[:3], 1, *color(last)[:3]] + ([0, 1, 1, 0] if fades else [])
    return {"ty": "gf", "o": still(100), "r": 1, "t": 2 if radial else 1, "s": still(list(start)), "e": still(list(end)),
            "h": still(0), "a": still(0), "g": {"p": 2, "k": still(stops)}}

def group(*items, name="Group", **transform):
    return {"ty": "gr", "nm": name, "it": [*items, {"ty": "tr", **motion(**transform)}]}

class Movie:
    def __init__(self, name, size, frames, rate=60):
        self.file = {"v": "5.9.0", "fr": rate, "ip": 0, "op": frames, "w": size[0], "h": size[1], "nm": name, "ddd": 0, "assets": [], "layers": []}
        self.frames = frames
    def layer(self, name, *shapes, parent=None, more=None, **transform):
        layers = self.file["layers"]
        layers.append({"ddd": 0, "ind": len(layers) + 1, "ty": 4, "nm": name, "sr": 1, "ks": motion(**transform), "ao": 0,
                       "shapes": list(shapes), "ip": 0, "op": self.frames, "st": 0, "bm": 0, **({"parent": parent} if parent else {}), **(more or {})})
        return len(layers)
    def null(self, name, **transform):
        at = self.layer(name, **transform)
        self.file["layers"][-1]["ty"] = 3; del self.file["layers"][-1]["shapes"]
        return at

def check():
    movie = Movie("Check", (96, 96), 50)
    movie.layer("Check", group(shape([[31, 50], [43, 62], [66, 37]], closed=False), stroke("ffffff", 7)),
                {"ty": "tm", "s": still(0), "e": keys((18, 0), (36, 100), ease=OUT), "o": still(0), "m": 1})
    movie.layer("Disc", group(ellipse((0, 0), (80, 80)), fill("1f9d6b")), p=(48, 48), s=keys((0, [0, 0, 100]), (14, [112, 112, 100]), (21, [100, 100, 100])))
    movie.layer("Ring", group(ellipse((0, 0), (80, 80)), stroke("1f9d6b", keys((8, 6), (34, 0)))), p=(48, 48),
                s=keys((8, [70, 70, 100]), (34, [118, 118, 100]), ease=OUT), o=keys((8, 70), (34, 0)))
    return movie.file

def ring():
    movie = Movie("Ring", (64, 64), 90)
    movie.layer("Arc", group(ellipse((0, 0), (48, 48)), stroke("2f6fed", 6)),
                {"ty": "tm", "s": keys((0, 0), (45, 5), (90, 100)), "e": keys((0, 5), (45, 80), (90, 105)), "o": still(0), "m": 1},
                p=(32, 32), r=keys((0, 0), (90, 360), ease=LINEAR))
    movie.layer("Track", group(ellipse((0, 0), (48, 48)), stroke("dfe7f7", 6)), p=(32, 32))
    return movie.file

def wave(width, height, length, depth):
    points = [[x, 0 if (at % 2) else height] for at, x in enumerate(range(-length, width + 2 * length + 1, length // 2))]
    return [*points, [width + 2 * length, depth], [-length, depth]]

def sea(points):
    """Round crests, and a straight bottom."""
    form = path(points, True, 0.25)
    for at in (-1, -2):
        form["i"][at] = form["o"][at] = [0, 0]
    form["i"][0], form["o"][-3] = [0, 0], [0, 0]
    return {"ty": "sh", "ks": still(form)}

def boat():
    movie = Movie("Boat", (200, 160), 120)
    movie.layer("Front", group(sea(wave(200, 8, 40, 60)), fill("2f6fed")), p=keys((0, [0, 112]), (120, [-40, 112]), ease=LINEAR))
    rocking = movie.null("Rocking", p=keys((0, [100, 104]), (30, [100, 98]), (60, [100, 104]), (90, [100, 99]), (120, [100, 104])),
                         r=keys((0, -5), (60, 5), (120, -5)))
    movie.layer("Sail", group(shape([[3, -62], [34, -14], [3, -14]]), fill("f2553d")), parent=rocking)
    movie.layer("Jib", group(shape([[-3, -52], [-3, -14], [-24, -14]]), fill("f7a072")), parent=rocking)
    movie.layer("Mast", group(rect((0, -32), (3, 64), 1), fill("5b4636")), parent=rocking)
    movie.layer("Hull", group(shape([[-42, -10], [42, -10], [28, 12], [-28, 12]]), fill("7a4b2e")), parent=rocking)
    movie.layer("Back", group(sea(wave(200, 8, 40, 70)), fill("8fb4f7")), p=keys((0, [-40, 102]), (120, [0, 102]), ease=LINEAR))
    return movie.file

def harbor():
    movie, whole = Movie("Harbor", (400, 300), 240), 240
    def turn(to, by=1.0):
        return keys((0, -to), (whole / 2, to * by), (whole, -to))
    for at in range(4):
        x, y, wing = 60 + at * 85, 50 + at % 2 * 26, lambda up: path([[-14, -up], [0, 0], [14, -up]], False, 0.2)
        beats = [(step * 20, wing(9 if step % 2 else -5)) for step in range(13)]
        movie.layer(f"Gull {at + 1}", group(morph(*beats), stroke("3c4a5e", 2.4)), p=keys((0, [x, y]), (whole / 2, [x + 24, y - 10]), (whole, [x, y])))
    for at in range(3):
        start = at * 60
        arc = keys((start, [70 + at * 110, 262]), (start + 50, [130 + at * 110, 262]))
        arc["k"][0].update(to=[14, -50], ti=[-14, -50])
        movie.layer(f"Fish {at + 1}", group(shape([[-9, 0], [0, -5], [9, 0], [0, 5]], smooth=0.2), shape([[-9, 0], [-15, -5], [-15, 5]]), fill("f2b134")),
                    more={"ao": 1, "ip": start, "op": start + 50}, p=arc)
    movie.layer("Near sea", group(sea(wave(400, 9, 50, 80)), fill("1d4fb8")), p=keys((0, [0, 258]), (whole, [-100, 258]), ease=LINEAR))
    for at, (x, y, scale, hull, sail) in enumerate([(110, 236, 100, "7a2e2e", "f4f1ea"), (235, 226, 80, "2e5a7a", "f7c873"), (330, 218, 62, "3c6e47", "f2a0a0")]):
        base = movie.null(f"Boat {at + 1}", p=keys((0, [x, y]), (whole / 2, [x + 8, y - 7]), (whole, [x, y])), r=turn(4 + at), s=(scale, scale))
        wind = [(step * 30, path([[4, -70], [38 + (6 if step % 2 else -4), -34], [36, -14], [4, -14]], True, 0.08)) for step in range(9)]
        movie.layer(f"Sail {at + 1}", group(morph(*wind), fill(sail)), parent=base)
        flag = [(step * 15, path([[0, -78], [10, -80 + (4 if step % 2 else -2)], [20, -77 - (4 if step % 2 else -2)], [20, -69], [10, -72], [0, -70]], True, 0.15)) for step in range(17)]
        movie.layer(f"Flag {at + 1}", group(morph(*flag), fill("e0433a")), parent=base)
        movie.layer(f"Mast {at + 1}", group(rect((1, -44), (3, 76), 1), fill("4d3b2f")), parent=base)
        arm = movie.layer(f"Arm {at + 1}", group(rect((0, 7), (3.4, 15), 1.7), fill("f0c3a0")), parent=base, p=(-18, -26), r=keys(*[(step * 30, 150 if step % 2 else 100) for step in range(9)]))
        movie.layer(f"Hand {at + 1}", group(ellipse((0, 0), (5, 5)), fill("f0c3a0")), parent=arm, p=(0, 15))
        movie.layer(f"Head {at + 1}", group(ellipse((-18, -36), (12, 12)), fill("f0c3a0")), group(shape([[-25, -38], [-11, -38], [-13, -44], [-23, -44]]), fill("26384f")), parent=base)
        movie.layer(f"Body {at + 1}", group(rect((-18, -20), (13, 20), 5), fill("26384f")), parent=base)
        movie.layer(f"Hull {at + 1}", group(shape([[-40, -12], [44, -12], [32, 12], [-28, 12]]), fill(hull)), group(rect((2, -4), (70, 3), 1), fill("ffffff", 60)), parent=base)
    movie.layer("Middle sea", group(sea(wave(400, 8, 50, 90)), fill("2f6fed")), p=keys((0, [-50, 236]), (whole, [0, 236]), ease=LINEAR))
    beam = movie.null("Lamp", p=(352, 112), r=keys((0, -30), (whole / 2, 30), (whole, -30)))
    movie.layer("Beam", group(shape([[0, -3], [-150, -26], [-150, 26], [0, 3]]), gradient("fff3b0", "fff3b0", (0, 0), (-150, 0), fades=True)), parent=beam)
    movie.layer("Lamp room", group(rect((352, 112), (16, 14), 2), fill("ffe08a")), group(shape([[340, 105], [364, 105], [352, 94]]), fill("b23a3a")))
    movie.layer("Tower", group(shape([[341, 145], [363, 145], [364, 162], [340, 162]]), fill("d0483e")), group(shape([[343, 119], [361, 119], [367, 212], [337, 212]]), fill("f6f2ea")))
    for at in range(6):
        x, height = 24 + at * 44, 46 + (at * 29) % 34
        windows = [group(rect((x - 8 + column * 16, 206 - height + 14 + line * 16), (8, 9), 1), fill("ffd76e" if (at + column + line) % 3 else "5d7391")) for column in range(2) for line in range(2)]
        movie.layer(f"House {at + 1}", *windows, group(rect((x, 206 - height / 2), (36, height), 2), fill(["c9756b", "7f9bb5", "d8a65f", "8aa77a", "b58aa5", "6f8fae"][at])))
        movie.layer(f"Smoke {at + 1}", group(ellipse((0, 0), (10, 10)), fill("eef2f7")), p=keys((0, [x, 200 - height]), (whole / 2, [x + 12, 160 - height]), (whole, [x, 200 - height])), o=keys((0, 0), (40, 80), (whole / 2, 0), (whole, 0)), s=keys((0, [40, 40, 100]), (whole / 2, [190, 190, 100]), (whole, [40, 40, 100])))
    for at in range(3):
        peak = [[-90, 90], [-34, 14 + at * 9], [6, 40], [44, 6 + at * 5], [96, 90]]
        movie.layer(f"Hill {at + 1}", group(shape(peak, smooth=0.06), fill(["9fb6d4", "b3c6df", "c5d4e8"][at])), p=(90 + at * 115, 122))
    for at in range(5):
        y, width = 34 + (at * 37) % 60, 46 + at * 8
        cloud = [group(ellipse((0, 0), (width, 18)), fill("ffffff", 90)), group(ellipse((-width / 5, -8), (width / 2.2, 20)), fill("ffffff", 90)), group(ellipse((width / 6, -6), (width / 2.6, 16)), fill("ffffff", 90))]
        movie.layer(f"Cloud {at + 1}", *cloud, p=keys((0, [30 + at * 82, y]), (whole / 2, [52 + at * 82, y]), (whole, [30 + at * 82, y])))
    ray = [shape([[-2.5, -34], [2.5, -34], [1.2, -46], [-1.2, -46]]), fill("ffc94d"),
           {"ty": "rp", "c": still(12), "o": still(0), "m": 1, "tr": {**motion(r=30), "so": still(100), "eo": still(100)}}]
    movie.layer("Rays", group(*ray), p=(70, 66), r=keys((0, 0), (whole, 90), ease=LINEAR))
    movie.layer("Sun", group(ellipse((0, 0), (52, 52)), gradient("ffe48a", "ffb52e", (0, 0), (26, 0), radial=True)), p=(70, 66), s=keys((0, [100, 100, 100]), (whole / 2, [107, 107, 100]), (whole, [100, 100, 100])))
    movie.layer("Sky", group(rect((200, 150), (400, 300)), gradient("bfe0ff", "f4f9ff", (0, 0), (0, 230))))
    return movie.file

folder = pathlib.Path(sys.argv[1]); folder.mkdir(parents=True, exist_ok=True)
for name, make in [("check", check), ("ring", ring), ("boat", boat), ("harbor", harbor)]:
    text = json.dumps(make(), separators=(",", ":"))
    (folder / f"{name}.json").write_text(text)
    print(f"{name}: {len(json.loads(text)['layers'])} layers, {len(text)} bytes")
