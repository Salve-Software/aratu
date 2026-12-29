//! Reads texts as outlines, from the glyphs in the file or from the font of the app.

use std::collections::HashMap;

use aratu_ui::Weight;
use aratu_ui::canvas::{OutlinedTexts, TextStyle};
use aratu_vector::{Cap, Join, Point};

use super::Reading;
use super::moments::{number, point};
use crate::bezier::Bezier;
use crate::json::Value;
use crate::model::{Group, Ink, Line, Motion, Position, Shape, Style};
use crate::props::{Key, Pace, Prop};

const USUAL_ASCENT: f32 = 75.0;
const USUAL_SPACE: f32 = 25.0;
const USUAL_MITER: f32 = 4.0;
const THOUSANDTHS: f32 = 1_000.0;
const PERCENT: f32 = 100.0;
const LONGEST_TEXT: usize = 2_000;
const MOST_TEXTS: usize = 200;

// The glyphs of a file are outlines at a font size of 100.
#[derive(Default)]
pub(super) struct Letters<'j> {
    fonts: HashMap<String, Font>,
    own: HashMap<(String, String, String), (f32, Option<Value<'j>>)>,
    of_the_app: Option<OutlinedTexts>,
}

#[derive(Clone, Default)]
struct Font {
    family: String,
    style: String,
    weight: String,
    ascent: f32,
}

struct Document {
    lines: Vec<String>,
    font: Font,
    size: f32,
    line_height: f32,
    tracking: f32,
    share_before: f32,
    room: Option<[Point; 2]>,
    rise: f32,
}

fn text_of(of: Value, name: &str) -> String {
    let text = of.get(name).and_then(Value::text);
    text.unwrap_or_default().into_owned()
}

impl Font {
    fn weight(&self) -> Weight {
        let said = format!("{} {}", self.weight, self.style).to_lowercase();
        let named = [
            ("thin", Weight::THIN),
            ("extrabold", Weight::HEAVY),
            ("semibold", Weight::SEMIBOLD),
            ("bold", Weight::BOLD),
            ("light", Weight::LIGHT),
            ("medium", Weight::MEDIUM),
            ("heavy", Weight::HEAVY),
            ("black", Weight::BLACK),
        ];
        let number = self.weight.trim().parse().ok().map(Weight);
        let found = || named.iter().find(|(name, _)| said.contains(name));
        number.unwrap_or_else(|| found().map_or(Weight::REGULAR, |(_, weight)| *weight))
    }

    fn is_italic(&self) -> bool {
        let style = self.style.to_lowercase();
        style.contains("italic") || style.contains("oblique")
    }
}

impl<'j> Letters<'j> {
    pub(super) fn new(root: Value<'j>) -> Self {
        let mut letters = Self::default();
        let fonts = root.get("fonts").and_then(|fonts| fonts.get("list"));
        for font in fonts.into_iter().flat_map(Value::items) {
            let ascent = font.get("ascent").and_then(number);
            let own = Font {
                family: text_of(font, "fFamily"),
                style: text_of(font, "fStyle"),
                weight: text_of(font, "fWeight"),
                ascent: ascent.unwrap_or(USUAL_ASCENT),
            };
            letters.fonts.insert(text_of(font, "fName"), own);
        }
        for letter in root.get("chars").into_iter().flat_map(Value::items) {
            let of = ["ch", "fFamily", "style"].map(|name| text_of(letter, name));
            let width = letter.get("w").and_then(number).unwrap_or(0.0);
            let shapes = letter.get("data").and_then(|data| data.get("shapes"));
            letters.own.insert(of.into(), (width, shapes));
        }
        letters
    }

    fn has_all(&self, document: &Document) -> bool {
        let mut letters = document.lines.iter().flat_map(|line| line.chars());
        letters.all(|letter| {
            letter.is_whitespace() || self.own.contains_key(&document.font.key(letter))
        })
    }

    fn advance(&self, document: &Document, letter: char) -> f32 {
        let own = self.own.get(&document.font.key(letter));
        let width = own.map_or(USUAL_SPACE, |(width, _)| *width);
        width / PERCENT * document.size + document.spacing()
    }
}

impl Font {
    fn key(&self, letter: char) -> (String, String, String) {
        (letter.to_string(), self.family.clone(), self.style.clone())
    }
}

impl Document {
    fn spacing(&self) -> f32 {
        self.tracking / THOUSANDTHS * self.size
    }

    fn style(&self) -> TextStyle {
        let style = TextStyle::new(self.size)
            .weight(self.font.weight())
            .letter_spacing(self.spacing());
        if self.font.is_italic() {
            style.italic()
        } else {
            style
        }
    }

    // The start of the baseline.
    fn place(&self, line: usize, width: f32) -> Point {
        let down = self.line_height * line as f32 - self.rise;
        match self.room {
            Some([[left, top], [room, _]]) => {
                let ascent = self.font.ascent / PERCENT * self.size;
                [
                    left + (room - width) * self.share_before,
                    top + ascent + down,
                ]
            }
            None => [-width * self.share_before, down],
        }
    }

    fn wrapped(&self, mut width_of: impl FnMut(&str) -> f32) -> Vec<String> {
        let Some([_, [room, _]]) = self.room else {
            return self.lines.clone();
        };
        let mut lines = Vec::new();
        for line in &self.lines {
            let mut now = String::new();
            for word in line.split_inclusive(' ') {
                let longer = format!("{now}{word}");
                if !now.is_empty() && width_of(longer.trim_end()) > room {
                    lines.push(std::mem::replace(&mut now, word.to_owned()));
                } else {
                    now = longer;
                }
            }
            lines.push(now);
        }
        lines
    }
}

fn moved(at: Point, scale: f32) -> Motion {
    Motion {
        position: Position::Together(Prop::Still(at)),
        scale: Prop::Still([scale; 2]),
        ..Motion::at_rest()
    }
}

impl<'j> Reading<'j> {
    pub(super) fn text(&mut self, of: Value<'j>) -> Option<usize> {
        let text = of.get("t")?;
        self.texts_read += 1;
        if self.texts_read > MOST_TEXTS {
            self.note(&format!("a text beyond the limit of {MOST_TEXTS}"));
            return Some(self.add_shapes(Vec::new()));
        }
        let mut animators = text.get("a").into_iter().flat_map(Value::items);
        if animators.any(|animator| animator.get("a").is_some()) {
            self.note("a text animator");
        }
        if text.get("p").is_some_and(|path| path.get("m").is_some()) {
            self.note("text on a path");
        }
        let documents = self.slotted(text.get("d")?);
        if documents.get("x").is_some() {
            self.note("an expression");
        }
        let keys = documents.get("k").map(|keys| {
            let keys = keys.items().filter_map(|key| {
                let time = key.get("t").and_then(number).unwrap_or(0.0);
                Some((time, key.get("s")?))
            });
            keys.collect::<Vec<_>>()
        });
        let keys = keys.unwrap_or_else(|| vec![(0.0, documents)]);
        let mut shapes = Vec::new();
        for (at, (time, document)) in keys.iter().enumerate() {
            let until = keys.get(at + 1).map(|(time, _)| *time);
            let motion = if keys.len() == 1 {
                Motion::at_rest()
            } else {
                shown_between((at > 0).then_some(*time), until)
            };
            let group = Group {
                name: 0,
                motion: self.add_motion(motion),
                shapes: self.document(*document)?,
            };
            shapes.push(Shape::Group(group));
        }
        Some(self.add_shapes(shapes))
    }

    fn document(&mut self, of: Value<'j>) -> Option<usize> {
        let side = |name: &str| of.get(name).and_then(number);
        let name = text_of(of, "f");
        let font = self.letters.fonts.get(&name).cloned();
        let mut said: String = text_of(of, "t").chars().take(LONGEST_TEXT).collect();
        match side("ca") {
            Some(1.0) => said = said.to_uppercase(),
            Some(2.0) => self.note("small caps"),
            _ => {}
        }
        let justify = side("j").unwrap_or(0.0) as u8;
        if justify > 2 {
            self.note("justified text");
        }
        let size = side("s")?.max(0.0);
        let document = Document {
            lines: said
                .split(['\r', '\n', '\u{3}'])
                .map(str::to_owned)
                .collect(),
            size,
            line_height: side("lh").unwrap_or(size * 1.2),
            tracking: side("tr").unwrap_or(0.0),
            share_before: [0.0, 1.0, 0.5, 0.0, 1.0, 0.5, 0.0][usize::from(justify.min(6))],
            room: of.get("sz").and_then(point).map(|size| {
                let corner = of.get("ps").and_then(point);
                [corner.unwrap_or_default(), size]
            }),
            rise: side("ls").unwrap_or(0.0),
            font: font.unwrap_or_default(),
        };
        let mut shapes = if self.letters.has_all(&document) {
            self.with_own_letters(&document)
        } else {
            self.note(&format!("the font “{name}”, which is not in the file"));
            self.in_the_font_of_the_app(&document)
        };
        shapes.extend(inks(of));
        Some(self.add_shapes(shapes))
    }

    fn with_own_letters(&mut self, document: &Document) -> Vec<Shape> {
        let width_of = |letters: &Letters, line: &str| {
            let widths = line.chars().map(|letter| letters.advance(document, letter));
            widths.sum::<f32>()
        };
        let lines = document.wrapped(|line| width_of(&self.letters, line));
        let mut shapes = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            let shown = line.trim_end();
            let width = width_of(&self.letters, shown) - document.spacing();
            let [mut x, y] = document.place(at, width);
            for letter in shown.chars() {
                let own = self.letters.own.get(&document.font.key(letter));
                let list = own.and_then(|(_, shapes)| *shapes);
                if list.is_none() && !letter.is_whitespace() {
                    self.note(&format!("the letter “{letter}”, which has no outline"));
                }
                if let Some(list) = list {
                    let group = Group {
                        name: 0,
                        motion: self.add_motion(moved([x, y], document.size / PERCENT)),
                        shapes: self.shapes(list, 0),
                    };
                    shapes.push(Shape::Group(group));
                }
                x += self.letters.advance(document, letter);
            }
        }
        shapes
    }

    fn in_the_font_of_the_app(&mut self, document: &Document) -> Vec<Shape> {
        let mut texts = self.letters.of_the_app.take().unwrap_or_default();
        let style = document.style();
        let lines = document.wrapped(|line| texts.line(line, style).1);
        let mut shapes = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            let (steps, width) = texts.line(line.trim_end(), style);
            let outlines = Bezier::all_of(&steps).into_iter();
            let outlines = outlines.map(|outline| Shape::Path(Prop::Still(outline)));
            let shapes_of_line = outlines.collect();
            let place = document.place(at, width - document.spacing());
            let group = Group {
                name: 0,
                motion: self.add_motion(moved(place, 1.0)),
                shapes: self.add_shapes(shapes_of_line),
            };
            shapes.push(Shape::Group(group));
        }
        self.letters.of_the_app = Some(texts);
        shapes
    }
}

// The first one is in front.
fn inks(of: Value) -> Vec<Shape> {
    let color = |name: &str| {
        let mut channels = of.get(name)?.items().filter_map(Value::number);
        let channel = |of: Option<f32>| Some(of?.clamp(0.0, 1.0));
        let color = [
            channel(channels.next())?,
            channel(channels.next())?,
            channel(channels.next())?,
        ];
        Some((color, channels.next().unwrap_or(1.0)))
    };
    let style = |(color, opacity): ([f32; 3], f32), line| {
        Shape::Style(Box::new(Style {
            names: [0; 2],
            ink: Ink::Color(Prop::Still(color)),
            opacity: Prop::Still(opacity),
            line,
            is_even_odd: false,
        }))
    };
    let fill = color("fc").map(|color| style(color, None));
    let width = of.get("sw").and_then(number).filter(|width| *width > 0.0);
    let line = width.map(|width| Line {
        width: Prop::Still(width),
        cap: Cap::Butt,
        join: Join::Miter,
        miter: Prop::Still(USUAL_MITER),
        dashes: Vec::new(),
        dash_offset: Prop::Still(0.0),
    });
    let line = color("sc").zip(line);
    let line = line.map(|(color, line)| style(color, Some(line)));
    let is_line_in_front = of.get("of").is_some_and(Value::is_on);
    let inks = if is_line_in_front {
        [line, fill]
    } else {
        [fill, line]
    };
    inks.into_iter().flatten().collect()
}

fn shown_between(from: Option<f32>, until: Option<f32>) -> Motion {
    let key = |time: f32, value: f32| Key {
        time,
        value,
        pace: Pace::Holds,
    };
    let before = from.map(|from| [key(f32::MIN, 0.0), key(from, 1.0)]);
    let mut keys = Vec::from(before.unwrap_or([key(f32::MIN, 1.0), key(f32::MIN, 1.0)]));
    keys.extend(until.map(|until| key(until, 0.0)));
    Motion {
        opacity: Prop::Keys(keys),
        ..Motion::at_rest()
    }
}
