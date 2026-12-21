"""Builds layers.ttf, a font of 1,000 units per em whose glyphs each exercise one part of COLR:
seven of version 1 and `stacked`, of version 0. `unboxed` has no clip box.

    python3 crates/aratu-text/tests/fixtures/layers.py crates/aratu-text/tests/fixtures/layers.ttf
"""

import sys

from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables.otTables import CompositeMode, ExtendMode, PaintFormat

RED, GREEN, BLUE, WHITE, BLACK = range(5)


def rectangle(x0, y0, x1, y1):
    pen = TTGlyphPen(None)
    pen.moveTo((x0, y0))
    pen.lineTo((x0, y1))
    pen.lineTo((x1, y1))
    pen.lineTo((x1, y0))
    pen.closePath()
    return pen.glyph()


SHAPES = {
    ".notdef": rectangle(0, 0, 0, 0),
    "em": rectangle(0, 0, 1000, 1000),
    "left": rectangle(0, 0, 500, 1000),
    "inner": rectangle(250, 250, 750, 750),
}
COLORED = ["halves", "gradient", "radial", "sweep", "masked", "moved", "stacked", "unboxed"]


def solid(index, alpha=1.0):
    return {"Format": PaintFormat.PaintSolid, "PaletteIndex": index, "Alpha": alpha}


def glyph(shape, paint):
    return {"Format": PaintFormat.PaintGlyph, "Glyph": shape, "Paint": paint}


def layers(*paints):
    return {"Format": PaintFormat.PaintColrLayers, "Layers": list(paints)}


def line(*stops, extend=ExtendMode.PAD):
    stops = [{"StopOffset": at, "PaletteIndex": index, "Alpha": alpha} for at, index, alpha in stops]
    return {"ColorStop": stops, "Extend": extend}


PAINTS = {
    "halves": layers(
        glyph("em", solid(BLUE)),
        glyph("left", solid(RED, 0.5)),
    ),
    "gradient": glyph(
        "em",
        {
            "Format": PaintFormat.PaintLinearGradient,
            "ColorLine": line((0.0, RED, 1.0), (1.0, BLUE, 1.0)),
            "x0": 0, "y0": 0, "x1": 1000, "y1": 0, "x2": 0, "y2": 1000,
        },
    ),
    "radial": glyph(
        "em",
        {
            "Format": PaintFormat.PaintRadialGradient,
            "ColorLine": line((0.0, WHITE, 1.0), (1.0, BLACK, 1.0)),
            "x0": 500, "y0": 500, "r0": 0, "x1": 500, "y1": 500, "r1": 500,
        },
    ),
    "sweep": glyph(
        "em",
        {
            "Format": PaintFormat.PaintSweepGradient,
            "ColorLine": line((0.0, RED, 1.0), (0.5, GREEN, 1.0), (1.0, BLUE, 1.0)),
            "centerX": 500, "centerY": 500, "startAngle": 0.0, "endAngle": 360.0,
        },
    ),
    "masked": {
        "Format": PaintFormat.PaintComposite,
        "CompositeMode": CompositeMode.SRC_IN,
        "SourcePaint": glyph("em", solid(GREEN)),
        "BackdropPaint": glyph("inner", solid(RED)),
    },
    "moved": {
        "Format": PaintFormat.PaintTranslate,
        "dx": 500, "dy": 0,
        "Paint": glyph("left", solid(GREEN)),
    },
    "stacked": [("em", RED), ("inner", GREEN)],
    "unboxed": {
        "Format": PaintFormat.PaintScale,
        "scaleX": 0.5, "scaleY": 0.5,
        "Paint": glyph("em", solid(RED)),
    },
}

names = list(SHAPES) + COLORED
builder = FontBuilder(1000, isTTF=True)
builder.setupGlyphOrder(names)
builder.setupCharacterMap({0xE000 + index: name for index, name in enumerate(COLORED)})
empty = rectangle(0, 0, 0, 0)
builder.setupGlyf({**SHAPES, **{name: empty for name in COLORED}})
left_edges = {"inner": 250}
builder.setupHorizontalMetrics({name: (1000, left_edges.get(name, 0)) for name in names})
builder.setupHorizontalHeader(ascent=1000, descent=0)
builder.setupNameTable({"familyName": "Aratu Layers", "styleName": "Regular"})
builder.setupOS2(sTypoAscender=1000, usWinAscent=1000, usWinDescent=0)
builder.setupPost()
boxes = {
    name: (0, 0, 1000, 1000)
    for name, paint in PAINTS.items()
    if name != "unboxed" and isinstance(paint, dict)
}
builder.font["COLR"] = buildCOLR(PAINTS, clipBoxes=boxes, glyphMap=builder.font.getReverseGlyphMap())
palette = [(255, 0, 0, 255), (0, 255, 0, 255), (0, 0, 255, 255), (255, 255, 255, 255), (0, 0, 0, 255)]
builder.font["CPAL"] = buildCPAL([[tuple(c / 255 for c in color) for color in palette]])
builder.save(sys.argv[1])
