//! Loads the files of elements. Elements that show the same file share it.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

use aratu_ui::background;

use crate::model::{Movie, NameId};
use crate::parts::Parts;
use crate::read::Error;
use crate::source::LottieSource;

// Read on the UI thread, as that takes less time than a trip to another thread.
const FEW_BYTES: usize = 4 << 10;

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

impl Asked {
    pub(crate) fn at_once(&self) -> Option<Loaded> {
        let kept = KEPT.with_borrow(|kept| {
            let own = kept.iter().find(|(asked, _)| asked == self);
            own.and_then(|(_, parts)| parts.upgrade())
        });
        if kept.is_some() {
            return Some(Loaded(kept));
        }
        let is_quick = self.source.len().is_some_and(|bytes| bytes <= FEW_BYTES);
        is_quick.then(|| self.kept(self.make()))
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
        let made = background(move || fetched.make()).await;
        self.kept(made)
    }

    fn make(&self) -> Result<Made, Error> {
        let movie = self.source.read()?;
        let mut unknown = Vec::new();
        let played = self.played(&movie, &mut unknown);
        let rules = self.rules(&movie, &mut unknown);
        Ok(Made {
            parts: Parts::new(movie, played, rules),
            unknown,
        })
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

    fn rules(&self, movie: &Movie, unknown: &mut Vec<String>) -> Vec<NameId> {
        let id_of = |name: &String| {
            let id = movie.id_of(name);
            if id.is_none() {
                let names = listed(movie.names.iter().skip(1).map(String::as_str));
                unknown.push(format!(
                    "no layer or shape named “{name}”. Its names: {names}"
                ));
            }
            id.unwrap_or_default()
        };
        self.names.iter().map(id_of).collect()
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
