//! The widgets of an app, as its `Cargo.toml` tells the phones of them before anything runs.

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::languages::{Languages, Said};

const CRATE: &str = "aratu-widgets";

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Settings {
    name: String,
    title: Said,
    about: Said,
    #[serde(default = "Size::all")]
    sizes: Vec<Size>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Size {
    Small,
    Medium,
    Large,
}

// Where the app has several languages, the title and what is said of it are the keys of the texts in each.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Widget {
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) about: String,
    pub(crate) sizes: Vec<Size>,
}

impl Size {
    fn all() -> Vec<Self> {
        vec![Self::Small, Self::Medium, Self::Large]
    }
}

pub(crate) fn of(
    settings: Vec<Settings>,
    languages: &mut Languages,
    is_used: impl Fn(&str) -> bool,
) -> Result<Vec<Widget>> {
    if !settings.is_empty() && !is_used(CRATE) {
        bail!("the `widgets` in Cargo.toml need the feature `widgets` of `aratu`");
    }
    let mut widgets: Vec<Widget> = Vec::new();
    for Settings {
        name,
        title,
        about,
        sizes,
    } in settings
    {
        if !is_function(&name) {
            bail!("{name:?} in `widgets` is not the name of a function, as `next_tide` is");
        }
        if widgets.iter().any(|widget| widget.name == name) {
            bail!("{name:?} is twice in `widgets`");
        }
        if sizes.is_empty() {
            bail!("the widget {name:?} has no size: small, medium or large");
        }
        let mut say = |what: &str, said: Said| -> Result<String> {
            let key = format!("widget_{name}_{what}");
            let text = languages.add(&key, said)?;
            Ok(if languages.said.contains_key(&key) {
                key
            } else {
                text
            })
        };
        let (title, about) = (say("title", title)?, say("about", about)?);
        widgets.push(Widget {
            name,
            title,
            about,
            sizes,
        });
    }
    Ok(widgets)
}

pub(crate) fn told_of_missing_code(widgets: &[Widget]) -> String {
    let names = widgets.iter().map(|widget| &*widget.name);
    let names = names.collect::<Vec<_>>().join(", ");
    format!(
        "nobody would draw the widgets of `Cargo.toml`: `src/lib.rs` needs the line \
         `aratu::widgets!(look, {names});`, where `look` returns the `Config` of the app"
    )
}

fn is_function(name: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_lowercase() || letter == '_';
    name.starts_with(is_letter)
        && name
            .chars()
            .all(|letter| is_letter(letter) || letter.is_ascii_digit())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::languages::tests::languages;

    fn read(settings: &str, languages: &mut Languages) -> Result<Vec<Widget>> {
        let settings = serde_json::from_str(settings).expect("settings");
        of(settings, languages, |_| true)
    }

    pub(crate) fn tide() -> Widget {
        Widget {
            name: "tide".into(),
            title: "Next tide".into(),
            about: "When it comes, and how high".into(),
            sizes: vec![Size::Small, Size::Medium],
        }
    }

    #[test]
    fn a_widget_has_a_function_a_title_and_sizes() {
        let settings = r#"[{ "name": "tide", "title": "Next tide", "about": "When it comes, and how high",
            "sizes": ["small", "medium"] }]"#;
        let read_of = |settings: &str| read(settings, &mut Languages::default());
        assert_eq!(read_of(settings).expect("one"), [tide()]);
        for (from, to, told) in [
            ("\"tide\"", "\"Next tide\"", "name of a function"),
            ("[\"small\", \"medium\"]", "[]", "has no size"),
        ] {
            let error = read_of(&settings.replace(from, to)).expect_err("not that");
            assert!(error.to_string().contains(told), "{error}");
        }
        let without = of(
            serde_json::from_str(settings).expect("settings"),
            &mut Languages::default(),
            |_| false,
        );
        let error = without.expect_err("no feature").to_string();
        assert!(error.contains("feature `widgets`"), "{error}");
        assert!(told_of_missing_code(&[tide()]).contains("`aratu::widgets!(look, tide);`"));
    }

    #[test]
    fn a_title_is_said_in_each_language_of_the_app() {
        let settings = r#"[{ "name": "tide", "title": { "en": "Next tide", "pt": "Próxima maré" },
            "about": "Marés" }]"#;
        let mut languages = languages(&["en", "pt"]);
        let widgets = read(settings, &mut languages).expect("one");
        assert_eq!(
            [&*widgets[0].title, &*widgets[0].about],
            ["widget_tide_title", "Marés"]
        );
        assert_eq!(widgets[0].sizes, Size::all());
        assert_eq!(
            languages.said["widget_tide_title"],
            ["Next tide", "Próxima maré"]
        );
    }
}
