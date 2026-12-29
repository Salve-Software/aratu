//! Reads the layers of a composition, and links them to their parents and mattes.

use std::collections::HashMap;

use super::moments::{number, stretch};
use super::{Error, MOST_LAYERS, Reading};
use crate::json::Value;
use crate::model::{Content, Ink, Layer, Mask, MaskMode, Matte, Nested, Rectangle, Shape, Style};
use crate::props::Prop;

const BLENDS: [&str; 18] = [
    "Normal",
    "Multiply",
    "Screen",
    "Overlay",
    "Darken",
    "Lighten",
    "Color Dodge",
    "Color Burn",
    "Hard Light",
    "Soft Light",
    "Difference",
    "Exclusion",
    "Hue",
    "Saturation",
    "Color",
    "Luminosity",
    "Add",
    "Hard Mix",
];

struct Links {
    parent: Option<i32>,
    matte: Option<(MatteMode, Option<i32>)>,
}

#[derive(Clone, Copy)]
struct MatteMode {
    is_by_light: bool,
    is_inverted: bool,
}

fn whole(of: Value, name: &str) -> Option<i32> {
    Some(of.get(name)?.number()? as i32)
}

fn matte_mode(layer: Value) -> Option<MatteMode> {
    let mode = whole(layer, "tt").filter(|mode| (1..=4).contains(mode))?;
    Some(MatteMode {
        is_by_light: mode > 2,
        is_inverted: mode % 2 == 0,
    })
}

fn goes_in_circles(parents: &[Option<usize>], from: usize) -> bool {
    let mut around = std::iter::successors(parents[from], |layer| parents[*layer]);
    around.nth(parents.len()).is_some()
}

impl<'j> Reading<'j> {
    pub(super) fn layers(&mut self, list: Value<'j>) -> Result<Vec<Layer>, Error> {
        let (mut layers, mut links) = (Vec::new(), Vec::new());
        let mut places = HashMap::new();
        for of in list.items() {
            self.layers_read += 1;
            if self.layers_read > MOST_LAYERS {
                return Err(Error::TooLarge);
            }
            if let Some(index) = whole(of, "ind") {
                places.entry(index).or_insert(layers.len());
            }
            links.push(Links {
                parent: whole(of, "parent"),
                matte: matte_mode(of).map(|mode| (mode, whole(of, "tp"))),
            });
            self.layer = self.name(of);
            layers.push(self.layer(of));
        }
        self.layer = 0;
        let place_of = |index: Option<i32>| places.get(&index?).copied();
        let parents: Vec<_> = links.iter().map(|links| place_of(links.parent)).collect();
        for (at, Links { matte, .. }) in links.into_iter().enumerate() {
            layers[at].parent = parents[at].filter(|_| !goes_in_circles(&parents, at));
            let Some((mode, by_index)) = matte else {
                continue;
            };
            let above = at.checked_sub(1).filter(|_| by_index.is_none());
            if let Some(layer) = place_of(by_index).or(above).filter(|layer| *layer != at) {
                layers[at].matte = Some(Matte {
                    layer,
                    is_by_light: mode.is_by_light,
                    is_inverted: mode.is_inverted,
                });
                layers[layer].is_only_a_matte |= by_index.is_none();
            }
        }
        Ok(layers)
    }

    fn layer(&mut self, of: Value<'j>) -> Layer {
        self.note_what_is_not_drawn(of);
        let content = self.content(of);
        let mut motion = self.motion(of.get("ks"));
        motion.follows_path = of.get("ao").is_some_and(Value::is_on);
        let has_masks = of.get("hasMask").is_none_or(Value::is_on);
        let masks = of.get("masksProperties").filter(|_| has_masks);
        let masks = masks.into_iter().flat_map(Value::items);
        let masks: Vec<_> = masks.filter_map(|mask| self.mask(mask)).collect();
        let masks = (!masks.is_empty()).then(|| {
            self.movie.masks.push(masks);
            self.movie.masks.len() - 1
        });
        let time = |name: &str, usual: f32| of.get(name).and_then(number).unwrap_or(usual);
        Layer {
            name: self.layer,
            parent: None,
            motion: self.add_motion(motion),
            frames: [time("ip", f32::MIN), time("op", f32::MAX)],
            is_hidden: of.get("hd").is_some_and(Value::is_on),
            is_only_a_matte: of.get("td").is_some_and(Value::is_on),
            masks,
            matte: None,
            content,
        }
    }

    fn content(&mut self, of: Value<'j>) -> Content {
        let id = of.get("refId").and_then(Value::text).unwrap_or_default();
        let kind = whole(of, "ty");
        let content = match kind {
            Some(0) => self.nested(of, &id).map(Content::Layers),
            Some(1) => self.solid(of).map(Content::Shapes),
            Some(2) => self.pictures.get(&*id).copied().map(Content::Picture),
            Some(3) => Some(Content::Nothing),
            Some(4) => {
                let shapes = of.get("shapes").map(|shapes| self.shapes(shapes, 0));
                Some(shapes.map_or(Content::Nothing, Content::Shapes))
            }
            Some(5) => self.text(of).map(Content::Shapes),
            _ => None,
        };
        content.unwrap_or_else(|| {
            let missing = |what: &str| format!("the {what} “{id}”, which is not in the file");
            self.note(&match kind {
                Some(0) => missing("composition"),
                Some(1) => "a solid without a size or a color".into(),
                Some(2) => missing("image"),
                Some(5) => "a text without a size".into(),
                Some(6) => "a layer of sound".into(),
                Some(13) => "a camera".into(),
                _ => "a layer of an unknown type".into(),
            });
            Content::Nothing
        })
    }

    fn nested(&mut self, of: Value<'j>, id: &str) -> Option<Nested> {
        let comp = *self.comps.get(id)?;
        let [width, height] = self.movie.size;
        let side = |name: &str, whole: f32| of.get(name).and_then(number).unwrap_or(whole);
        let remap = of.get("tm").is_some().then(|| {
            let rate = self.movie.rate;
            let remap = self.number(of, "tm", 0.0).map(|seconds| seconds * rate);
            self.movie.remaps.push(remap);
            self.movie.remaps.len() - 1
        });
        Some(Nested {
            comp,
            size: [side("w", width), side("h", height)],
            start: side("st", 0.0),
            stretch: of.get("sr").and_then(stretch).unwrap_or(1.0),
            remap,
        })
    }

    fn solid(&mut self, of: Value<'j>) -> Option<usize> {
        let size = [number(of.get("sw")?)?, number(of.get("sh")?)?];
        let color = of.get("sc")?.text()?;
        let digits = u32::from_str_radix(color.trim_start_matches('#').get(..6)?, 16).ok()?;
        let channel = |shift: u32| ((digits >> shift) & 0xff) as f32 / 255.0;
        let whole = Rectangle {
            center: Prop::Still(size.map(|side| side / 2.0)),
            size: Prop::Still(size),
            radius: Prop::Still(0.0),
            is_reversed: false,
        };
        let fill = Style {
            names: [0; 2],
            ink: Ink::Color(Prop::Still([16, 8, 0].map(channel))),
            opacity: Prop::Still(1.0),
            line: None,
            is_even_odd: false,
        };
        let shapes = vec![
            Shape::Rectangle(Box::new(whole)),
            Shape::Style(Box::new(fill)),
        ];
        Some(self.add_shapes(shapes))
    }

    fn mask(&mut self, of: Value<'j>) -> Option<Mask> {
        let mode = of.get("mode").and_then(Value::text);
        let opacity = self.percent(of, "o", 1.0);
        let is_solid = matches!(opacity, Prop::Still(opacity) if opacity >= 1.0);
        if !is_solid && matches!(mode.as_deref(), Some("l" | "d")) {
            self.note("a translucent mask in the mode Lighten or Darken");
        }
        Some(Mask {
            mode: match mode.as_deref().unwrap_or("a") {
                "n" => return None,
                "s" => MaskMode::Subtract,
                "i" | "d" => MaskMode::Intersect,
                "f" => MaskMode::Difference,
                _ => MaskMode::Add,
            },
            is_inverted: of.get("inv").is_some_and(Value::is_on),
            outline: self.bezier(of, "pt")?,
            opacity,
            growth: self.number(of, "x", 0.0),
        })
    }

    fn note_what_is_not_drawn(&mut self, of: Value<'j>) {
        let is_on = |effect: &Value| {
            let names = ["mn", "nm"].map(|name| effect.get(name).and_then(Value::text));
            let is_for_code = |name: &str| name.ends_with(" Control");
            let is_control = names.iter().flatten().any(|name| is_for_code(name));
            !is_control && effect.get("en").is_none_or(Value::is_on)
        };
        for effect in of
            .get("ef")
            .into_iter()
            .flat_map(Value::items)
            .filter(is_on)
        {
            let name = effect.get("nm").and_then(Value::text).unwrap_or_default();
            self.note(&format!("the effect “{name}”"));
        }
        if of
            .get("sy")
            .is_some_and(|styles| styles.items().next().is_some())
        {
            self.note("a layer style, such as a shadow or a glow");
        }
        let blend = whole(of, "bm").and_then(|mode| usize::try_from(mode).ok());
        if let Some(name) = blend
            .filter(|mode| *mode > 0)
            .and_then(|mode| BLENDS.get(mode))
        {
            self.note(&format!("the blend mode {name}"));
        }
        if of.get("mb").is_some_and(Value::is_on) {
            self.note("motion blur");
        }
    }
}
