//! Loads the files of elements. Elements that show the same file share it.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

use aratu_ui::background;

use crate::model::{Movie, Shape};
use crate::parts::Parts;
use crate::read::Error;
use crate::source::LottieSource;
use crate::ways::Rule;

// Up to here a file is loaded on the UI thread, as that takes less time than a trip to another thread.
const FEW_BYTES: usize = 4 << 10;
const FEW_LAYERS: usize = 16;

type Kept = Vec<(Asked, Weak<Parts>)>;

thread_local! {
    static KEPT: RefCell<Kept> = const { RefCell::new(Vec::new()) };
    static TOLD: RefCell<HashSet<String>> = RefCell::default();
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    pub(crate) source: LottieSource,
    pub(crate) between: Option<[String; 2]>,
    pub(crate) names: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct Loaded(Option<Arc<Parts>>);

struct Made {
    parts: Parts,
    unknown: Vec<String>,
}

impl PartialEq for Loaded {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(one), Some(other)) => Arc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        }
    }
}

impl Loaded {
    pub(crate) fn parts(self) -> Option<Arc<Parts>> {
        self.0
    }
}

fn tell_once(what: String) {
    let is_new = TOLD.with_borrow_mut(|told| told.insert(what.clone()));
    if is_new {
        eprintln!("aratu: {what}");
    }
}

fn listed<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<_> = names.map(|name| format!("“{name}”")).collect();
    if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    }
}

// For a wrong way those that end as it does, as the rest of it may be of another place in the file.
fn known(name: &str, movie: &Movie) -> String {
    let Some((_, last)) = name.rsplit_once('/') else {
        let names = listed(movie.names.iter().skip(1).map(String::as_str));
        return format!("Its names: {names}");
    };
    let ways = movie.ways();
    let ending = |way: &&String| way.rsplit('/').next() == Some(last);
    let alike: Vec<_> = ways.iter().filter(ending).collect();
    if alike.is_empty() {
        format!("Its paths: {}", listed(ways.iter().map(String::as_str)))
    } else {
        let alike = listed(alike.into_iter().map(String::as_str));
        format!("Its paths to a “{last}”: {alike}")
    }
}

fn takes_no_time(movie: &Movie) -> bool {
    let repeats = |shape: &Shape| matches!(shape, Shape::Repeat(_));
    let is_small = movie.bytes <= FEW_BYTES && movie.layers_shown <= FEW_LAYERS;
    is_small && !movie.shapes.iter().flatten().any(repeats)
}

impl Asked {
    pub(crate) fn at_once(&self) -> Option<Loaded> {
        let kept = KEPT.with_borrow(|kept| {
            let own = kept.iter().find(|(asked, _)| asked == self);
            own.and_then(|(_, parts)| parts.upgrade())
        });
        if kept.is_some() {
            return Some(Loaded(kept));
        }
        let is_small = self.source.len().is_some_and(|bytes| bytes <= FEW_BYTES);
        match is_small.then(|| self.source.read())? {
            Ok(movie) if !takes_no_time(&movie) => None,
            movie => Some(self.kept(movie.map(|movie| self.made_of(movie)))),
        }
    }

    pub(crate) async fn load(self) -> Loaded {
        let source = match self.source.fetched().await {
            Ok(source) => source,
            Err(error) => return self.kept(Err(error)),
        };
        let fetched = Self {
            source,
            ..self.clone()
        };
        let make = move || {
            let movie = fetched.source.read();
            movie.map(|movie| fetched.made_of(movie))
        };
        self.kept(background(make).await)
    }

    fn made_of(&self, movie: Arc<Movie>) -> Made {
        let mut unknown = Vec::new();
        let played = self.played(&movie, &mut unknown);
        let rules = self.rules(&movie, &mut unknown);
        Made {
            parts: Parts::new(movie, played, rules),
            unknown,
        }
    }

    fn played(&self, movie: &Movie, unknown: &mut Vec<String>) -> [f32; 2] {
        let Some(ends) = &self.between else {
            return movie.frames;
        };
        let mut place = |name: &String| {
            let mark = movie.marks.iter().find(|mark| mark.name == *name);
            if mark.is_none() {
                let marks = listed(movie.marks.iter().map(|mark| mark.name.as_str()));
                unknown.push(format!("no marker “{name}”. Its markers: {marks}"));
            }
            mark.map(|mark| mark.frames)
        };
        let [from, to] = ends.each_ref().map(&mut place);
        let [first, last] = movie.frames;
        let first = from.map_or(first, |[from, _]| from);
        [first, to.map_or(last, |[_, to]| to).max(first)]
    }

    fn rules(&self, movie: &Movie, unknown: &mut Vec<String>) -> Vec<Rule> {
        let rule_of = |name: &String| {
            let rule = Rule::of(name, movie);
            if cfg!(debug_assertions) && !movie.has_what(&rule) {
                unknown.push(format!(
                    "no layer or shape “{name}”. {}",
                    known(name, movie)
                ));
            }
            rule
        };
        self.names.iter().map(rule_of).collect()
    }

    fn kept(&self, made: Result<Made, Error>) -> Loaded {
        let Made { parts, unknown } = match made {
            Ok(made) => made,
            Err(error) => {
                tell_once(format!("{} cannot be shown: {error}", self.source.said()));
                return Loaded(None);
            }
        };
        if cfg!(debug_assertions) {
            let said = self.source.said();
            for what in unknown {
                tell_once(format!("{said} has {what}"));
            }
            for what in &parts.stage.movie.not_drawn {
                tell_once(format!("{said} is not drawn completely: {what}"));
            }
        }
        let parts = Arc::new(parts);
        KEPT.with_borrow_mut(|kept| {
            kept.retain(|(_, parts)| parts.strong_count() > 0);
            kept.push((self.clone(), Arc::downgrade(&parts)));
        });
        Loaded(Some(parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LottieFile;

    fn loads_at_once(source: LottieSource) -> bool {
        let asked = Asked {
            source,
            between: None,
            names: Vec::new(),
        };
        asked.at_once().is_some()
    }

    #[test]
    fn a_name_that_leads_nowhere_is_told_with_those_that_are_there() {
        let file = r#"{"w":9,"h":9,"fr":30,"ip":0,"op":9,"layers":[{"ty":4,"nm":"Boat","shapes":[
            {"ty":"gr","nm":"Hull","it":[{"ty":"fl","nm":"Fill 1"}]},
            {"ty":"gr","nm":"Sail","it":[{"ty":"fl","nm":"Fill 1"}]}]}]}"#;
        let file = LottieFile::read(file).expect("a movie");
        let told = |name: &str| {
            let asked = Asked {
                source: file.clone().into(),
                between: None,
                names: vec![name.into()],
            };
            asked.made_of(Arc::clone(&file.0)).unknown.join("; ")
        };
        for known in ["Boat", "Fill 1", "Hull/Fill 1", "Boat/Sail"] {
            assert_eq!(told(known), "");
        }
        assert_eq!(
            told("Mast"),
            "no layer or shape “Mast”. Its names: “Boat”, “Hull”, “Fill 1”, “Sail”"
        );
        assert_eq!(
            told("Boat/Fill 1"),
            "no layer or shape “Boat/Fill 1”. Its paths to a “Fill 1”: “Boat/Hull/Fill 1”, \
             “Boat/Sail/Fill 1”"
        );
        assert_eq!(
            told("Boat/Mast"),
            "no layer or shape “Boat/Mast”. Its paths: “Boat”, “Boat/Hull”, “Boat/Hull/Fill 1”, \
             “Boat/Sail”, “Boat/Sail/Fill 1”"
        );
    }

    #[test]
    fn a_file_that_shows_a_lot_is_left_to_another_thread_also_if_it_is_short() {
        let layer = |shapes: &str| format!(r#"{{"ty":4,"shapes":[{shapes}]}}"#);
        let with = |layers: &[String]| {
            let layers = layers.join(",");
            let file = format!(r#"{{"w":9,"h":9,"fr":30,"ip":0,"op":9,"layers":[{layers}]}}"#);
            Arc::<[u8]>::from(file.into_bytes()).into()
        };
        assert!(loads_at_once(with(&[layer("")])));
        assert!(!loads_at_once(with(&vec![layer(""); FEW_LAYERS + 1])));
        assert!(!loads_at_once(with(&[layer(r#"{"ty":"rp","tr":{}}"#)])));
        assert!(loads_at_once(b"{".into()), "to tell why");
        let harbor = LottieFile::read(include_bytes!("tests/files/harbor.json"));
        assert!(!loads_at_once(harbor.expect("a movie").into()));
    }
}
