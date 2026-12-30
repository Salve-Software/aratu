//! Reads values and their keyframes.

use aratu_ui::Curve;
use aratu_vector::Point;

use super::Reading;
use crate::bezier::{Bezier, Corner, Segment};
use crate::json::Value;
use crate::model::{Motion, Position};
use crate::props::{Between, Key, Pace, Prop, Way};

const FARTHEST: f32 = 1e6;
const LEAST_STRETCH: f32 = 1e-3;
const OUT_OF_SCREEN: f32 = 0.01;

type Bend = Option<[Point; 2]>;

pub(super) fn within_reach(number: f32) -> f32 {
    number.clamp(-FARTHEST, FARTHEST)
}

pub(super) fn number(value: Value) -> Option<f32> {
    let number = value.number().or_else(|| value.items().next()?.number())?;
    Some(within_reach(number))
}

pub(super) fn stretch(value: Value) -> Option<f32> {
    number(value).filter(|by| by.abs() >= LEAST_STRETCH)
}

pub(super) fn point(value: Value) -> Option<Point> {
    let mut sides = value.items().filter_map(Value::number);
    let mut side = || Some(within_reach(sides.next()?));
    Some([side()?, side()?])
}

fn numbers(value: Value) -> Option<Vec<f32>> {
    let numbers: Vec<f32> = value.items().filter_map(Value::number).collect();
    (!numbers.is_empty()).then_some(numbers)
}

// Old files have channels up to 255, and not up to 1.
fn color(value: Value) -> Option<[f32; 3]> {
    let mut channels = value.items().filter_map(Value::number);
    let color = [channels.next()?, channels.next()?, channels.next()?];
    let whole = if color.iter().any(|channel| *channel > 1.0) {
        255.0
    } else {
        1.0
    };
    Some(color.map(|channel| (channel / whole).clamp(0.0, 1.0)))
}

fn bezier(value: Value) -> Option<Bezier> {
    let value = if value.is_array() {
        value.items().next()?
    } else {
        value
    };
    let points = |name: &str| {
        value
            .get(name)
            .into_iter()
            .flat_map(Value::items)
            .map(point)
    };
    let (mut before, mut after) = (points("i"), points("o"));
    let corners = points("v").map(|at| {
        let at = at?;
        let beside = |handle: Option<Option<Point>>| {
            let [x, y] = handle.flatten().unwrap_or_default();
            [at[0] + x, at[1] + y]
        };
        Some(Corner {
            at,
            before: beside(before.next()),
            after: beside(after.next()),
        })
    });
    Some(Bezier {
        corners: corners.collect::<Option<_>>()?,
        is_closed: value.get("c").is_some_and(Value::is_on),
    })
}

fn along_axis(handle: Option<Value>, side: &str, axis: usize) -> Option<f32> {
    let along = handle?.get(side)?;
    let last = || along.items().last();
    along
        .number()
        .or_else(|| along.items().nth(axis).or_else(last)?.number())
}

fn curve(key: Value, axis: usize) -> Curve {
    let side = |handle: &str, side: &str| along_axis(key.get(handle), side, axis);
    let ends = [
        side("o", "x"),
        side("o", "y"),
        side("i", "x"),
        side("i", "y"),
    ];
    match ends {
        [Some(x1), Some(y1), Some(x2), Some(y2)] => {
            let [x1, x2] = [x1, x2].map(|x| x.clamp(0.0, 1.0));
            Curve::new(x1, within_reach(y1), x2, within_reach(y2))
        }
        _ => Curve::LINEAR,
    }
}

fn pace(key: Value) -> Pace {
    if key.get("h").is_some_and(Value::is_on) {
        return Pace::Holds;
    }
    let [first, second] = [0, 1].map(|axis| curve(key, axis));
    if first == second {
        Pace::Eased(first)
    } else {
        Pace::EasedByAxis([first, second])
    }
}

fn bend(key: Value) -> Bend {
    let ends = ["to", "ti"].map(|name| key.get(name).and_then(point).unwrap_or_default());
    (ends != [[0.0; 2]; 2]).then_some(ends)
}

// In old files a keyframe has its end value too, and the last one has only a time.
fn keys<T: Between>(
    list: Value,
    read: impl Fn(Value) -> Option<T>,
) -> Option<(Vec<Key<T>>, Vec<Bend>)> {
    let (mut keys, mut bends) = (Vec::<Key<T>>::new(), Vec::new());
    let mut end = None;
    for key in list.items() {
        let time = key.get("t").and_then(number).unwrap_or(0.0);
        let time = keys.last().map_or(time, |before| time.max(before.time));
        let before = end.take();
        let Some(value) = key.get("s").and_then(&read).or_else(|| before.clone()) else {
            continue;
        };
        if let Some(before) = before.filter(|before| *before != value) {
            bends.push(None);
            keys.push(Key {
                time,
                value: before,
                pace: Pace::Holds,
            });
        }
        end = key.get("e").and_then(&read);
        bends.push(bend(key));
        keys.push(Key {
            time,
            value,
            pace: pace(key),
        });
    }
    (!keys.is_empty()).then_some((keys, bends))
}

fn has_keys(value: Value) -> bool {
    let first = value.items().next();
    first.is_some_and(|first| first.get("t").is_some())
}

impl<'j> Reading<'j> {
    pub(super) fn slotted(&self, value: Value<'j>) -> Value<'j> {
        let slot = value.get("sid").and_then(Value::text);
        let slot = slot.and_then(|slot| self.slots?.get(&slot)?.get("p"));
        slot.unwrap_or(value)
    }

    fn read<T: Between>(
        &mut self,
        of: Value<'j>,
        name: &str,
        read: impl Fn(Value) -> Option<T>,
    ) -> Option<(Prop<T>, Vec<Bend>)> {
        let value = self.slotted(of.get(name)?);
        if value.get("x").is_some_and(|code| code.text().is_some()) {
            self.note("an expression");
        }
        let inner = if value.is_object() && value.get("v").is_none() {
            value.get("k")?
        } else {
            value
        };
        if has_keys(inner) {
            let (keys, bends) = keys(inner, read)?;
            return Some((Prop::Keys(keys), bends));
        }
        Some((Prop::Still(read(inner)?), Vec::new()))
    }

    pub(super) fn number(&mut self, of: Value<'j>, name: &str, usual: f32) -> Prop<f32> {
        let read = self.read(of, name, number);
        read.map_or(Prop::Still(usual), |(prop, _)| prop)
    }

    pub(super) fn percent(&mut self, of: Value<'j>, name: &str, usual: f32) -> Prop<f32> {
        self.number(of, name, usual * 100.0)
            .map(|percent| percent / 100.0)
    }

    pub(super) fn place(&mut self, of: Value<'j>, name: &str) -> Prop<Point> {
        let Some((mut prop, bends)) = self.read(of, name, point) else {
            return Prop::Still([0.0; 2]);
        };
        let Prop::Keys(keys) = &mut prop else {
            return prop;
        };
        for at in 1..keys.len() {
            let ([from, to], Some([out, into])) =
                ([at - 1, at].map(|at| keys[at].value), bends[at - 1])
            else {
                continue;
            };
            let beside = |point: Point, by: Point| [point[0] + by[0], point[1] + by[1]];
            let way = Segment([from, beside(from, out), beside(to, into), to]);
            if let Pace::Eased(curve) = keys[at - 1].pace {
                keys[at - 1].pace = Pace::Along(curve, Box::new(Way::new(way)));
            }
        }
        prop
    }

    pub(super) fn color(&mut self, of: Value<'j>, name: &str) -> Prop<[f32; 3]> {
        let read = self.read(of, name, color);
        read.map_or(Prop::Still([0.0; 3]), |(prop, _)| prop)
    }

    pub(super) fn numbers(&mut self, of: Value<'j>, name: &str) -> Option<Prop<Vec<f32>>> {
        self.read(of, name, numbers).map(|(prop, _)| prop)
    }

    pub(super) fn bezier(&mut self, of: Value<'j>, name: &str) -> Option<Prop<Bezier>> {
        self.read(of, name, bezier).map(|(prop, _)| prop)
    }

    fn position(&mut self, of: Value<'j>) -> Position {
        let split = of.get("p").filter(|place| {
            let has = |axis| place.get(axis).is_some();
            place.get("k").is_none() && has("x") && has("y")
        });
        match split {
            Some(split) => Position::Apart(Box::new(
                ["x", "y"].map(|axis| self.number(split, axis, 0.0)),
            )),
            None => Position::Together(self.place(of, "p")),
        }
    }

    pub(super) fn motion(&mut self, transform: Option<Value<'j>>) -> Motion {
        let Some(of) = transform else {
            return Motion::at_rest();
        };
        for name in ["rx", "ry", "or"] {
            let turned = self.read(of, name, numbers_or_one);
            let is_flat = |(prop, _): &(Prop<Vec<f32>>, _)| {
                let flat = |values: &Vec<f32>| values.iter().all(|side| side.abs() < OUT_OF_SCREEN);
                match prop {
                    Prop::Still(values) => flat(values),
                    Prop::Keys(keys) => keys.iter().all(|key| flat(&key.value)),
                }
            };
            if turned.is_some_and(|turned| !is_flat(&turned)) {
                self.note("a 3D rotation");
            }
        }
        let rotation = if of.get("r").is_some() { "r" } else { "rz" };
        let scale = self.read(of, "s", point);
        Motion {
            anchor: self.place(of, "a"),
            position: self.position(of),
            scale: scale.map_or(Prop::Still([1.0; 2]), |(scale, _)| {
                scale.map(|scale| scale.map(|percent| percent / 100.0))
            }),
            rotation: self.number(of, rotation, 0.0),
            skew: self.number(of, "sk", 0.0),
            skew_axis: self.number(of, "sa", 0.0),
            opacity: self.percent(of, "o", 1.0).map(|part| part.clamp(0.0, 1.0)),
            follows_path: false,
        }
    }
}

fn numbers_or_one(value: Value) -> Option<Vec<f32>> {
    value
        .number()
        .map(|number| vec![number])
        .or_else(|| numbers(value))
}
