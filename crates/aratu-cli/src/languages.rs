//! The languages of an app, and what it says to the systems in each of them: its name, and why it asks
//! for a permission.

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::output::warn;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub(crate) enum Said {
    Always(String),
    ByLanguage(BTreeMap<String, String>),
}

impl From<String> for Said {
    fn from(text: String) -> Self {
        Self::Always(text)
    }
}

impl Said {
    fn of_value(value: &Value) -> Option<Self> {
        let said = Self::deserialize(value).ok()?;
        let is_said = match &said {
            Self::Always(_) => true,
            Self::ByLanguage(texts) => !texts.is_empty() && texts.keys().all(|tag| is_tag(tag)),
        };
        is_said.then_some(said)
    }
}

// In the order of `Cargo.toml`: the first language is for who reads none of them. What is said in each has
// the key of Apple's systems, or is the name of the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Languages {
    pub(crate) tags: Vec<String>,
    pub(crate) said: BTreeMap<String, Vec<String>>,
}

impl Languages {
    pub(crate) fn new(tags: Vec<String>) -> Result<Self> {
        for (at, tag) in tags.iter().enumerate() {
            if !is_tag(tag) {
                bail!(
                    "{tag:?} in `languages` is no language: one is written as en, pt-BR or zh-Hant"
                );
            }
            if tags[..at].contains(tag) {
                bail!("{tag:?} is twice in `languages`");
            }
        }
        let said = BTreeMap::new();
        Ok(Self { tags, said })
    }

    pub(crate) fn add(&mut self, key: &str, said: Said) -> Result<String> {
        let texts = match said {
            Said::Always(text) => return Ok(text),
            Said::ByLanguage(texts) => texts,
        };
        if self.tags.is_empty() {
            let any = texts.get("en").or_else(|| texts.values().next());
            return Ok(any.cloned().unwrap_or_default());
        }
        let mut all = Vec::new();
        for tag in &self.tags {
            let Some(text) = text_in(tag, &texts) else {
                bail!("`{key}` is not said in {tag:?}, which is one of the `languages` of the app");
            };
            all.push(text.clone());
        }
        let first = all.first().cloned().unwrap_or_default();
        self.said.insert(key.to_owned(), all);
        Ok(first)
    }

    pub(crate) fn add_all(&mut self, info: &mut Map<String, Value>) -> Result<()> {
        for (key, value) in info {
            match Said::of_value(value) {
                Some(Said::Always(_)) if key.ends_with("UsageDescription") => self.miss(key),
                Some(said @ Said::ByLanguage(_)) => *value = self.add(key, said)?.into(),
                _ => {}
            }
        }
        Ok(())
    }

    fn miss(&self, key: &str) {
        if let [first, .., last] = &*self.tags {
            let example = format!("{key} = {{ {first} = \"…\", {last} = \"…\" }}");
            warn(
                "Languages",
                format!("`{key}` is the same in all of them: `{example}`"),
            );
        }
    }

    pub(crate) fn texts_of(&self, place: usize) -> impl Iterator<Item = (&str, &str)> {
        let said = self.said.iter();
        said.map(move |(key, texts)| (&**key, &*texts[place]))
    }
}

fn is_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    let is_language =
        matches!(language.len(), 2 | 3) && language.bytes().all(|byte| byte.is_ascii_lowercase());
    let is_part = |part: &str| {
        (2..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    is_language && parts.all(is_part)
}

// That of `pt` will do for `pt-BR`, if there is no other.
fn text_in<'a>(tag: &str, texts: &'a BTreeMap<String, String>) -> Option<&'a String> {
    let mut tags = std::iter::successors(Some(tag), |tag| {
        let (shorter, _) = tag.rsplit_once('-')?;
        Some(shorter)
    });
    tags.find_map(|tag| texts.get(tag))
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    pub(crate) fn languages(tags: &[&str]) -> Languages {
        let tags = tags.iter().map(|tag| (*tag).to_owned());
        Languages::new(tags.collect()).expect("languages")
    }

    fn by_language(texts: &[(&str, &str)]) -> Said {
        let texts = texts.iter();
        let texts = texts.map(|(tag, text)| ((*tag).to_owned(), (*text).to_owned()));
        Said::ByLanguage(texts.collect())
    }

    #[test]
    fn a_text_is_the_same_or_another_one_in_each_language() {
        let mut app = languages(&["en", "pt-BR", "ar"]);
        let same = app.add("CFBundleName", Said::Always("Tide".into()));
        assert_eq!(same.expect("a text"), "Tide");
        assert!(app.said.is_empty());

        let name = by_language(&[
            ("ar", "المد"),
            ("en", "Tide"),
            ("fr", "Marée"),
            ("pt", "Maré"),
        ]);
        assert_eq!(app.add("CFBundleName", name).expect("a text"), "Tide");
        let texts: Vec<_> = (0..3).flat_map(|place| app.texts_of(place)).collect();
        let expected = ["Tide", "Maré", "المد"].map(|text| ("CFBundleName", text));
        assert_eq!(texts, expected);
    }

    #[test]
    fn a_language_that_is_left_out_is_an_error() {
        let mut app = languages(&["en", "pt-BR"]);
        let refused = app.add("name", by_language(&[("en", "Tide"), ("fr", "Marée")]));
        let told = refused.expect_err("there is no Portuguese").to_string();
        assert!(
            told.starts_with("`name` is not said in \"pt-BR\""),
            "{told}"
        );
    }

    #[test]
    fn an_app_that_names_no_languages_gets_the_english_text() {
        let mut app = Languages::default();
        let said = by_language(&[("ar", "المد"), ("en", "Tide")]);
        assert_eq!(app.add("name", said).expect("a text"), "Tide");
        assert_eq!(app, Languages::default());
    }

    #[test]
    fn a_dictionary_of_apple_is_not_taken_for_languages() {
        let mut app = languages(&["en", "pt"]);
        let transport = json!({ "NSAllowsLocalNetworking": true });
        let screen = json!({ "UIColorName": "Sand" });
        let info = json!({
            "NSCameraUsageDescription": { "en": "To scan a code", "pt": "Para ler um código" },
            "NSAppTransportSecurity": transport,
            "UILaunchScreen": screen,
            "UIBackgroundModes": ["audio"],
        });
        let mut info = info.as_object().expect("a table").clone();
        app.add_all(&mut info).expect("two languages");
        assert_eq!(info["NSCameraUsageDescription"], "To scan a code");
        assert_eq!(
            (&info["NSAppTransportSecurity"], &info["UILaunchScreen"]),
            (&transport, &screen)
        );
        assert_eq!(
            app.said.keys().collect::<Vec<_>>(),
            ["NSCameraUsageDescription"]
        );
    }

    #[test]
    fn what_is_no_language_is_refused() {
        for tags in [&["English"][..], &["pt_BR"], &["en", "en"], &[""]] {
            let tags = tags.iter().map(|tag| (*tag).to_owned()).collect();
            assert!(Languages::new(tags).is_err());
        }
        assert_eq!(languages(&["en", "es-419", "zh-Hant-TW"]).tags.len(), 3);
    }
}
