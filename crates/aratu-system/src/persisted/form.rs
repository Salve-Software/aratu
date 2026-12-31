//! What a type takes instead of a value that it was read from: which fields may be missing, and what else each part can
//! be. It is found by trying, as `serde` says nothing of it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const UNUSUAL: &str = "\u{7}aratu";
const NUMBERS: [f64; 6] = [-1.0, 0.5, 300.0, 70_000.0, 5e9, 1e300];
const MOST_ITEMS: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Form {
    is_anything: bool,
    is_null: bool,
    is_bool: bool,
    numbers: Option<[bool; NUMBERS.len()]>,
    texts: Option<Texts>,
    items: Option<Option<Box<Self>>>,
    fields: Option<Fields>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Texts {
    Any,
    These(BTreeSet<String>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Fields {
    known: BTreeMap<String, (Form, bool)>,
    others: Option<Box<Form>>,
}

type CanBe<'a> = &'a dyn Fn(Value) -> bool;

impl Form {
    // A type can take more than one kind of value, so each of them is tried in each place.
    pub(super) fn of(value: &Value, can_be: CanBe<'_>) -> Self {
        let numbers = NUMBERS.map(|number| {
            let is_whole = number.fract() == 0.0 && number.abs() < 1e18;
            let whole = || json!(number as i64);
            can_be(if is_whole { whole() } else { json!(number) })
        });
        let is_number = value.is_number() || numbers.contains(&true);
        let this_text = || Some(Texts::These(BTreeSet::from([value.as_str()?.to_owned()])));
        let any_text = can_be(UNUSUAL.into()).then_some(Texts::Any);
        let items = value.as_array().map(|items| Self::of_items(items, can_be));
        let any_items = || can_be(json!([])).then_some(None);
        let fields = value.as_object();
        Self {
            is_anything: can_be(json!({ UNUSUAL: [[]] })),
            is_null: can_be(Value::Null),
            is_bool: value.is_boolean() || can_be(true.into()),
            numbers: is_number.then_some(numbers),
            texts: any_text.or_else(this_text),
            items: items.or_else(any_items),
            fields: fields.map(|fields| Fields::of(fields, can_be)),
        }
    }

    fn of_items(items: &[Value], can_be: CanBe<'_>) -> Option<Box<Self>> {
        let of_item = |at: usize| {
            let can_be_there = |other: Value| {
                let mut items = items.to_vec();
                items[at] = other;
                can_be(items.into())
            };
            Self::of(&items[at], &can_be_there)
        };
        let forms = (0..items.len().min(MOST_ITEMS)).map(of_item);
        forms.reduce(Self::or).map(Box::new)
    }

    pub(super) fn or(self, other: Self) -> Self {
        Self {
            is_anything: self.is_anything || other.is_anything,
            is_null: self.is_null || other.is_null,
            is_bool: self.is_bool || other.is_bool,
            numbers: either(self.numbers, other.numbers, |one, other| {
                std::array::from_fn(|at| one[at] || other[at])
            }),
            texts: either(self.texts, other.texts, |one, other| match (one, other) {
                (Texts::These(one), Texts::These(other)) => {
                    Texts::These(one.into_iter().chain(other).collect())
                }
                _ => Texts::Any,
            }),
            items: either(self.items, other.items, |one, other| {
                either(one, other, |one, other| Box::new(one.or(*other)))
            }),
            fields: either(self.fields, other.fields, Fields::or),
        }
    }

    // Of an `Option` that was empty nothing else is known, so it takes all.
    fn is_open(&self) -> bool {
        let is_simple = self.is_bool || self.numbers.is_some() || self.texts.is_some();
        self.is_anything || !is_simple && self.items.is_none() && self.fields.is_none()
    }

    pub(super) fn refuses(&self, value: &Value) -> Option<String> {
        if self.is_open() {
            return None;
        }
        let kind = |is_right: bool, told: &str| (!is_right).then(|| told.to_owned());
        match value {
            Value::Null => kind(self.is_null, "is empty"),
            Value::Bool(_) => kind(self.is_bool, "is a `bool`"),
            Value::Number(number) => {
                let Some(taken) = self.numbers else {
                    return Some("is a number".into());
                };
                let number = number.as_f64().unwrap_or_default();
                let is_like = |like: f64| {
                    let is_below = like < 0.0 && number < 0.0;
                    let is_part = like.fract() != 0.0 && number.fract() != 0.0;
                    is_below || is_part || like >= 300.0 && number >= like
                };
                let mut tried = NUMBERS.into_iter().zip(taken);
                let is_right = tried.all(|(like, is_taken)| is_taken || !is_like(like));
                kind(is_right, &format!("can be {number}"))
            }
            Value::String(text) => match &self.texts {
                None => Some("is a text".into()),
                Some(Texts::Any) => None,
                Some(Texts::These(known)) => {
                    kind(known.contains(text), &format!("can be {text:?}"))
                }
            },
            Value::Array(items) => match &self.items {
                None => Some("is a list".into()),
                Some(None) => None,
                Some(Some(form)) => items.iter().find_map(|item| form.refuses(item)),
            },
            Value::Object(fields) => match &self.fields {
                None => Some("has fields".into()),
                Some(known) => known.refuses(fields),
            },
        }
    }
}

impl Fields {
    fn of(fields: &Map<String, Value>, can_be: CanBe<'_>) -> Self {
        let with = |name: &str, other: Option<Value>| {
            let mut fields = fields.clone();
            match other {
                Some(other) => fields.insert(name.to_owned(), other),
                None => fields.remove(name),
            };
            can_be(fields.into())
        };
        let known = fields.iter().map(|(name, value)| {
            let form = Form::of(value, &|other| with(name, Some(other)));
            (name.clone(), (form, with(name, None)))
        });
        let known: BTreeMap<String, (Form, bool)> = known.collect();
        let takes = |other: &Value| with(UNUSUAL, Some(other.clone()));
        let of_all = || {
            let forms = known.values().map(|(form, _)| form.clone());
            forms.reduce(Form::or)
        };
        let others = if takes(&json!({ UNUSUAL: [[]] })) {
            Some(Form::default())
        } else {
            fields.values().any(takes).then(of_all).flatten()
        };
        Self {
            known,
            others: others.map(Box::new),
        }
    }

    // A value without a field was read as well, so that field may be missing.
    fn or(mut self, other: Self) -> Self {
        for (name, known) in &mut self.known {
            known.1 |= !other.known.contains_key(name);
        }
        for (name, (form, may_be_missing)) in other.known {
            let known = match self.known.remove(&name) {
                Some((own, own_may)) => (own.or(form), own_may || may_be_missing),
                None => (form, true),
            };
            self.known.insert(name, known);
        }
        self.others = either(self.others, other.others, |one, other| {
            Box::new(one.or(*other))
        });
        self
    }

    fn refuses(&self, fields: &Map<String, Value>) -> Option<String> {
        let other = |(name, value): (&String, &Value)| match self.known.get(name) {
            Some((form, _)) => {
                let told = form.refuses(value)?;
                Some(format!("has another `{name}`, which {told}"))
            }
            None => match &self.others {
                Some(form) => form.refuses(value),
                None => Some(format!("has `{name}` now")),
            },
        };
        let missing = |(name, (_, may_be_missing)): (&String, &(Form, bool))| {
            let is_missing = !may_be_missing && !fields.contains_key(name);
            is_missing.then(|| format!("has no `{name}` any more"))
        };
        let other = fields.iter().find_map(other);
        other.or_else(|| self.known.iter().find_map(missing))
    }
}

fn either<T>(one: Option<T>, other: Option<T>, both: impl FnOnce(T, T) -> T) -> Option<T> {
    match (one, other) {
        (Some(one), Some(other)) => Some(both(one, other)),
        (one, other) => one.or(other),
    }
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;

    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Boat {
        name: String,
        length: u8,
        #[serde(default)]
        color: Option<String>,
        kind: Kind,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Berth {
        row: u32,
        depth: f64,
    }

    #[derive(Serialize, Deserialize)]
    enum Kind {
        Dinghy,
        Barge { parts: Vec<Berth> },
    }

    fn form_of<T: DeserializeOwned>(samples: &[Value]) -> Form {
        let can_be = |other: Value| T::deserialize(other).is_ok();
        let forms = samples.iter().map(|sample| {
            assert!(can_be(sample.clone()), "{sample} is one");
            Form::of(sample, &can_be)
        });
        forms.reduce(Form::or).expect("a sample")
    }

    fn boats() -> Form {
        form_of::<Vec<Boat>>(&[
            json!([]),
            json!([
                { "name": "Ana", "length": 7, "color": null, "kind": "Dinghy" },
                { "name": "Bo", "length": 9, "kind": { "Barge": { "parts": [{ "row": 1, "depth": 2.5 }] } } },
            ]),
        ])
    }

    #[test]
    fn a_type_takes_what_it_can_read() {
        let form = boats();
        for boat in [
            json!({ "name": "", "length": 0, "kind": "Dinghy" }),
            json!({ "name": "Ana", "length": 255, "color": "red", "kind": "Dinghy", "crew": 3 }),
            json!({ "name": "Bo", "length": 1, "kind": { "Barge": { "parts": [] } } }),
            json!({ "name": "Bo", "length": 1, "kind": { "Barge": { "parts": [{ "row": 4_000_000, "depth": -1.0 }] } } }),
        ] {
            let sample = json!([boat]);
            assert!(Vec::<Boat>::deserialize(&sample).is_ok(), "{sample}");
            assert_eq!(form.refuses(&sample), None, "{sample}");
        }
    }

    #[test]
    fn what_it_cannot_read_is_told_with_its_place() {
        let form = boats();
        let boat = |name: &str, value: Value| {
            let mut boat = json!({ "name": "Ana", "length": 7, "kind": "Dinghy" });
            boat[name] = value;
            json!([boat])
        };
        let in_a_barge = |berth: Value| boat("kind", json!({ "Barge": { "parts": [berth] } }));
        for (sample, told) in [
            (json!({}), "has fields"),
            (
                json!([{ "name": "Ana", "kind": "Dinghy" }]),
                "has no `length` any more",
            ),
            (
                boat("length", json!(300)),
                "has another `length`, which can be 300",
            ),
            (
                boat("length", json!(-3)),
                "has another `length`, which can be -3",
            ),
            (
                boat("name", json!(7)),
                "has another `name`, which is a number",
            ),
            (
                boat("name", json!(null)),
                "has another `name`, which is empty",
            ),
            (
                boat("kind", json!("Ferry")),
                "has another `kind`, which can be \"Ferry\"",
            ),
            (
                boat("kind", json!({ "Ferry": {} })),
                "has another `kind`, which has `Ferry` now",
            ),
            (
                in_a_barge(json!({ "row": 1, "depth": 1.0, "side": "port" })),
                "has another `kind`, which has another `Barge`, which has another `parts`, which has `side` now",
            ),
        ] {
            assert!(Vec::<Boat>::deserialize(&sample).is_err(), "{sample}");
            assert_eq!(form.refuses(&sample).as_deref(), Some(told), "{sample}");
        }
    }

    #[test]
    fn a_map_takes_any_name_and_a_value_of_json_anything() {
        let days = form_of::<BTreeMap<String, bool>>(&[json!({ "2026-12-31": true })]);
        assert_eq!(days.refuses(&json!({ "2027-01-01": false })), None);
        let told = days.refuses(&json!({ "2027-01-01": 3 }));
        assert_eq!(told.as_deref(), Some("is a number"));
        let none = form_of::<Option<Berth>>(&[json!(null)]);
        assert_eq!(none.refuses(&json!({ "row": 1, "depth": 0.5 })), None);
        let any = form_of::<Value>(&[json!(3)]);
        assert_eq!(any.refuses(&json!([{ "a": null }])), None);
    }
}
