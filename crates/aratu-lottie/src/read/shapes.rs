//! Reads the shapes of a layer: outlines, styles and modifiers.

use aratu_vector::{Cap, Join};

use super::Reading;
use crate::json::Value;
use crate::model::{
    Ellipse, Gradient, Group, Ink, Line, Merge, Motion, Rectangle, Repeater, Shape, Star, Style,
    Trim,
};
use crate::props::Prop;

const DEEPEST: usize = 48;
const USUAL_MITER: f32 = 4.0;
const REVERSED: f32 = 3.0;

fn is_code(of: Value, name: &str, code: f32) -> bool {
    of.get(name).and_then(Value::number) == Some(code)
}

fn is_reversed(shape: Value) -> bool {
    is_code(shape, "d", REVERSED)
}

fn cap_of(line: Value) -> Cap {
    match line.get("lc").and_then(Value::number) {
        Some(1.0) => Cap::Butt,
        Some(3.0) => Cap::Square,
        _ => Cap::Round,
    }
}

fn join_of(line: Value) -> Join {
    match line.get("lj").and_then(Value::number) {
        Some(1.0) => Join::Miter,
        Some(3.0) => Join::Bevel,
        _ => Join::Round,
    }
}

impl<'j> Reading<'j> {
    pub(super) fn shapes(&mut self, list: Value<'j>, depth: usize) -> usize {
        let mut shapes = Vec::new();
        let is_shown = |shape: &Value| !shape.get("hd").is_some_and(Value::is_on);
        for shape in list.items().filter(is_shown) {
            shapes.extend(self.shape(shape, depth));
        }
        let cuts = |shape: &Shape| {
            let merge = [Merge::Subtract, Merge::Intersect, Merge::Exclude];
            matches!(shape, Shape::Merge(kind) if merge.contains(kind))
        };
        let is_line = |shape: &Shape| matches!(shape, Shape::Style(style) if style.line.is_some());
        let merged = shapes.iter().position(cuts);
        if merged.is_some_and(|at| shapes[at..].iter().any(is_line)) {
            self.note("a stroke around merged paths");
        }
        self.add_shapes(shapes)
    }

    pub(super) fn add_shapes(&mut self, shapes: Vec<Shape>) -> usize {
        self.movie.shapes.push(shapes);
        self.movie.shapes.len() - 1
    }

    pub(super) fn add_motion(&mut self, motion: Motion) -> usize {
        self.movie.motions.push(motion);
        self.movie.motions.len() - 1
    }

    fn shape(&mut self, of: Value<'j>, depth: usize) -> Option<Shape> {
        let kind = of.get("ty")?.text()?;
        Some(match &*kind {
            "gr" => Shape::Group(self.group(of, depth)?),
            "sh" => {
                let is_closed_in_an_old_file = of.get("closed").is_some_and(Value::is_on);
                Shape::Path(self.bezier(of, "ks")?.map(|mut outline| {
                    outline.is_closed |= is_closed_in_an_old_file;
                    if is_reversed(of) {
                        outline.reversed()
                    } else {
                        outline
                    }
                }))
            }
            "el" => Shape::Ellipse(Box::new(Ellipse {
                center: self.place(of, "p"),
                size: self.place(of, "s"),
                is_reversed: is_reversed(of),
            })),
            "rc" => Shape::Rectangle(Box::new(Rectangle {
                center: self.place(of, "p"),
                size: self.place(of, "s"),
                radius: self.number(of, "r", 0.0),
                is_reversed: is_reversed(of),
            })),
            "sr" => Shape::Star(Box::new(self.star(of))),
            "fl" | "st" | "gf" | "gs" => Shape::Style(Box::new(self.style(of, &kind)?)),
            "tm" => Shape::Trim(Box::new(Trim {
                ends: [self.percent(of, "s", 0.0), self.percent(of, "e", 1.0)],
                offset: self.number(of, "o", 0.0).map(|degrees| degrees / 360.0),
                is_over_all: is_code(of, "m", 2.0),
            })),
            "rd" => Shape::Round(self.number(of, "r", 0.0)),
            "rp" => Shape::Repeat(Box::new(self.repeater(of)?)),
            "mm" => Shape::Merge(match of.get("mm").and_then(Value::number) {
                Some(3.0) => Merge::Subtract,
                Some(4.0) => Merge::Intersect,
                Some(5.0) => Merge::Exclude,
                _ => Merge::Together,
            }),
            "tr" | "no" => return None,
            other => {
                self.note(match other {
                    "pb" => "a pucker or bloat",
                    "tw" => "a twist",
                    "op" => "an offset path",
                    "zz" => "a zig zag",
                    _ => "a shape of an unknown type",
                });
                return None;
            }
        })
    }

    fn group(&mut self, of: Value<'j>, depth: usize) -> Option<Group> {
        if depth >= DEEPEST {
            self.note("a group that is nested too deeply");
            return None;
        }
        let list = of.get("it")?;
        let is_transform = |shape: &Value| {
            let kind = shape.get("ty").and_then(Value::text);
            kind.as_deref() == Some("tr")
        };
        let motion = self.motion(list.items().find(is_transform));
        Some(Group {
            name: self.name(of),
            motion: self.add_motion(motion),
            shapes: self.shapes(list, depth + 1),
        })
    }

    fn star(&mut self, of: Value<'j>) -> Star {
        let inner = !is_code(of, "sy", 2.0) && of.get("ir").is_some();
        Star {
            center: self.place(of, "p"),
            points: self.number(of, "pt", 5.0),
            rotation: self.number(of, "r", 0.0),
            outer: [self.number(of, "or", 0.0), self.percent(of, "os", 0.0)],
            inner: inner.then(|| [self.number(of, "ir", 0.0), self.percent(of, "is", 0.0)]),
            is_reversed: is_reversed(of),
        }
    }

    fn style(&mut self, of: Value<'j>, kind: &str) -> Option<Style> {
        if of.get("bm").and_then(Value::number).unwrap_or(0.0) != 0.0 {
            self.note("the blend mode of a shape");
        }
        let is_gradient = kind.starts_with('g');
        let is_line = kind.ends_with('t') || kind == "gs";
        let slot = of.get("c").and_then(|color| color.get("sid")?.text());
        Some(Style {
            names: [self.name(of), slot.map_or(0, |slot| self.id_of(&slot))],
            ink: if is_gradient {
                Ink::Gradient(Box::new(self.gradient(of)?))
            } else {
                Ink::Color(self.color(of, "c"))
            },
            opacity: self.percent(of, "o", 1.0),
            line: is_line.then(|| self.line(of)),
            is_even_odd: !is_line && is_code(of, "r", 2.0),
        })
    }

    fn line(&mut self, of: Value<'j>) -> Line {
        let dashes = of.get("d").filter(|dashes| dashes.is_array());
        let dashes = dashes.into_iter().flat_map(Value::items);
        let (mut lengths, mut dash_offset) = (Vec::new(), Prop::Still(0.0));
        for dash in dashes {
            let length = self.number(dash, "v", 0.0);
            if dash.get("n").and_then(Value::text).as_deref() == Some("o") {
                dash_offset = length;
            } else {
                lengths.push(length);
            }
        }
        let usual = of.get("ml").and_then(Value::number);
        Line {
            width: self.number(of, "w", 1.0),
            cap: cap_of(of),
            join: join_of(of),
            miter: self.number(of, "ml2", usual.unwrap_or(USUAL_MITER)),
            dashes: lengths,
            dash_offset,
        }
    }

    fn gradient(&mut self, of: Value<'j>) -> Option<Gradient> {
        let colors = of.get("g")?;
        let count = colors.get("p").and_then(Value::number).unwrap_or(0.0);
        if is_code(of, "t", 3.0) {
            self.note("a conic gradient");
        }
        Some(Gradient {
            stops: self.numbers(colors, "k")?,
            colors: count.max(0.0) as usize,
            ends: [self.place(of, "s"), self.place(of, "e")],
            is_radial: is_code(of, "t", 2.0),
            highlight: [self.percent(of, "h", 0.0), self.number(of, "a", 0.0)],
        })
    }

    fn repeater(&mut self, of: Value<'j>) -> Option<Repeater> {
        let transform = of.get("tr")?;
        Some(Repeater {
            copies: self.number(of, "c", 1.0),
            offset: self.number(of, "o", 0.0),
            is_upward: is_code(of, "m", 2.0),
            motion: self.motion(Some(transform)),
            opacities: ["so", "eo"].map(|name| self.percent(transform, name, 1.0)),
        })
    }
}
