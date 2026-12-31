//! What an app keeps, told to `aratu build` and `aratu patch` while the tests of the app run. An update has to read what
//! the app of the store kept, and that one what the update keeps, as a phone can go back to it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::{env, fs, process};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::form::Form;

const TO: &str = "ARATU_KEPT";
const BEFORE: &str = "ARATU_KEPT_BEFORE";
const MOST_SAMPLES: usize = 40;
const MOST_ITEMS: usize = 6;

pub(super) type Read = fn(&Value) -> Result<(), String>;

#[derive(Debug, Default, Serialize, Deserialize)]
struct Told {
    values: BTreeMap<String, Kept>,
    #[serde(default)]
    problems: BTreeSet<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    samples: Vec<Value>,
    form: Form,
}

struct Asked {
    file: PathBuf,
    before: BTreeMap<String, Kept>,
    told: Told,
}

pub(super) fn is_asked() -> bool {
    ASKED.is_some()
}

static ASKED: LazyLock<Option<Mutex<Asked>>> = LazyLock::new(|| {
    let folder = PathBuf::from(env::var_os(TO)?);
    let before = env::var_os(BEFORE).map(PathBuf::from);
    Some(Mutex::new(Asked {
        file: folder.join(format!("{}.json", process::id())),
        before: before.map(|folder| all_in(&folder)).unwrap_or_default(),
        told: Told::default(),
    }))
});

pub(super) fn note(key: &str, value: &Value, read: Read) {
    if let Some(asked) = &*ASKED {
        let mut asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        if asked.note(key, value, read) {
            let told = serde_json::to_vec(&asked.told).unwrap_or_default();
            if let Err(error) = fs::write(&asked.file, told) {
                eprintln!("what the app keeps cannot be told to `aratu`: {error}");
            }
        }
    }
}

impl Asked {
    fn note(&mut self, key: &str, value: &Value, read: Read) -> bool {
        let before = self.before.get(key);
        let is_first = !self.told.values.contains_key(key);
        for sample in before
            .filter(|_| is_first)
            .iter()
            .flat_map(|kept| &kept.samples)
        {
            if let Err(error) = read(sample) {
                self.told.problems.insert(format!(
                    "{key:?}: the update cannot read what the app of the store keeps: {error}"
                ));
            }
        }
        let kept = self.told.values.entry(key.to_owned()).or_default();
        let short = with_few_items(value);
        let sample = if read(&short).is_ok() {
            short
        } else {
            value.clone()
        };
        let is_known = kept.samples.iter().any(|known| is_like(known, &sample));
        if is_known || kept.samples.len() >= MOST_SAMPLES {
            return is_first;
        }
        let form = Form::of(&sample, &|other| read(&other).is_ok());
        kept.form = if is_first {
            form
        } else {
            std::mem::take(&mut kept.form).or(form)
        };
        if let Some(told) = before.and_then(|before| before.form.refuses(&sample)) {
            self.told.problems.insert(format!(
                "{key:?}: the app of the store cannot read what the update keeps, if a phone goes back to it: it {told}"
            ));
        }
        kept.samples.push(sample);
        true
    }
}

fn all_in(folder: &Path) -> BTreeMap<String, Kept> {
    let mut all: BTreeMap<String, Kept> = BTreeMap::new();
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let told = fs::read(file.path()).ok();
        let told = told.and_then(|told| serde_json::from_slice::<Told>(&told).ok());
        for (key, Kept { samples, form }) in told.unwrap_or_default().values {
            match all.get_mut(&key) {
                Some(kept) => {
                    kept.samples.extend(samples);
                    kept.form = std::mem::take(&mut kept.form).or(form);
                }
                None => {
                    all.insert(key, Kept { samples, form });
                }
            }
        }
    }
    all
}

fn with_few_items(value: &Value) -> Value {
    match value {
        Value::Array(items) => {
            let mut few: Vec<Value> = Vec::new();
            for item in items.iter().map(with_few_items) {
                if few.len() < MOST_ITEMS && !few.iter().any(|known| is_like(known, &item)) {
                    few.push(item);
                }
            }
            few.into()
        }
        Value::Object(fields) => {
            let fields = fields.iter();
            let fields = fields.map(|(name, value)| (name.clone(), with_few_items(value)));
            Value::Object(fields.collect())
        }
        other => other.clone(),
    }
}

// A short text can be one of a few that a type knows, so each of those is looked at.
fn is_like(one: &Value, other: &Value) -> bool {
    let is_a_name = |text: &str| {
        text.len() < 32
            && text
                .chars()
                .all(|letter| letter.is_alphanumeric() || letter == '_')
    };
    match (one, other) {
        (Value::Null, Value::Null) | (Value::Bool(_), Value::Bool(_)) => true,
        (Value::Number(one), Value::Number(other)) => {
            one.is_f64() == other.is_f64() && one.is_i64() == other.is_i64()
        }
        (Value::String(one), Value::String(other)) => {
            one == other || !is_a_name(one) && !is_a_name(other)
        }
        (Value::Array(one), Value::Array(other)) => {
            let has = |all: &[Value], item: &Value| all.iter().any(|known| is_like(known, item));
            one.iter().all(|item| has(other, item)) && other.iter().all(|item| has(one, item))
        }
        (Value::Object(one), Value::Object(other)) => {
            one.len() == other.len()
                && one
                    .iter()
                    .all(|(name, value)| other.get(name).is_some_and(|other| is_like(value, other)))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;
    use serde_json::json;

    use super::*;

    #[derive(Serialize, Deserialize)]
    struct Habit {
        name: String,
        days: Vec<u32>,
    }

    #[derive(Serialize, Deserialize)]
    struct WithColor {
        name: String,
        days: Vec<u32>,
        color: String,
    }

    #[derive(Serialize, Deserialize)]
    struct WithOptionalColor {
        name: String,
        days: Vec<u32>,
        #[serde(default)]
        color: String,
    }

    #[derive(Serialize, Deserialize)]
    struct WithoutDays {
        name: String,
    }

    fn read<T: DeserializeOwned>(value: &Value) -> Result<(), String> {
        T::deserialize(value)
            .map(drop)
            .map_err(|error| error.to_string())
    }

    fn asked(before: BTreeMap<String, Kept>) -> Asked {
        Asked {
            file: PathBuf::new(),
            before,
            told: Told::default(),
        }
    }

    fn of_store() -> BTreeMap<String, Kept> {
        let mut store = asked(BTreeMap::new());
        let read = read::<Vec<Habit>>;
        assert!(store.note("habits", &json!([]), read));
        assert!(store.note(
            "habits",
            &json!([{ "name": "Read", "days": [1, 2, 3] }]),
            read
        ));
        let many = json!([{ "name": "Swim", "days": [] }, { "name": "Read a lot", "days": [9] }]);
        assert!(store.note("habits", &many, read));
        assert!(!store.note("habits", &many, read), "nothing new");
        let told = serde_json::to_vec(&store.told).expect("JSON");
        let told: Told = serde_json::from_slice(&told).expect("the same");
        told.values
    }

    fn problems<T: DeserializeOwned>(value: &Value) -> Vec<String> {
        let mut update = asked(of_store());
        update.note("habits", value, read::<T>);
        update.told.problems.into_iter().collect()
    }

    #[test]
    fn an_update_reads_what_the_store_kept_and_the_other_way_round() {
        let same = json!([{ "name": "Walk", "days": [4] }]);
        assert!(problems::<Vec<Habit>>(&same).is_empty());
        let with_color = json!([{ "name": "Walk", "days": [4], "color": "red" }]);
        assert!(problems::<Vec<WithOptionalColor>>(&with_color).is_empty());
        let told = problems::<Vec<WithColor>>(&with_color);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(
            told[0].contains("the update cannot read") && told[0].contains("missing field `color`")
        );
        let told = problems::<Vec<WithoutDays>>(&json!([{ "name": "Walk" }]));
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("the app of the store cannot read") && told[0].contains("`days`"));
    }
}
