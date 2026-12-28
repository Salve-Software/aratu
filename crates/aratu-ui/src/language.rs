//! Which of the languages of an app its user gets, by the ones that the user reads.

pub(crate) mod direction;
#[doc(hidden)]
pub mod plurals;
pub(crate) mod translations;
pub(crate) mod user;

use std::cell::{Cell, RefCell};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::host::environment::set_right_to_left;
use crate::phrases;
use direction::is_right_to_left;

pub(crate) type Languages = &'static [&'static str];

#[derive(Clone, Copy)]
struct Shown {
    place: usize,
    is_rtl: bool,
}

struct Choice {
    among: Languages,
    place: usize,
    tag: String,
    is_rtl: bool,
}

thread_local! {
    static OF_APP: Cell<Languages> = const { Cell::new(&[]) };
    static DIRECTION_IN_TEST: Cell<Option<bool>> = const { Cell::new(None) };
    static CHOICES: RefCell<Vec<Choice>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn set_of_app(languages: Languages) {
    if set_for_work(languages) {
        tell_direction();
    }
}

pub(crate) fn set_for_work(languages: Languages) -> bool {
    let are_others = OF_APP.replace(languages) != languages;
    if are_others {
        user::forget_locale();
        phrases::forget_language();
    }
    are_others
}

pub(crate) fn set_direction_in_test(is_right_to_left: bool) {
    DIRECTION_IN_TEST.set(Some(is_right_to_left));
    tell_direction();
}

pub(crate) fn tell_direction() {
    let languages = OF_APP.get();
    let own = || !languages.is_empty() && with_choice(languages, |choice| choice.is_rtl);
    set_right_to_left(DIRECTION_IN_TEST.get().unwrap_or_else(own));
}

pub(crate) fn of_app() -> Languages {
    OF_APP.get()
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&OF_APP, &[]);
    kept.ref_cell(&CHOICES, Vec::new());
    user::keep_per_app(kept);
}

pub(crate) fn forget() {
    OF_APP.set(&[]);
    CHOICES.take();
    user::forget_locale();
    phrases::forget_language();
    tell_direction();
}

pub(crate) fn tag_of_app() -> Option<String> {
    let languages = OF_APP.get();
    (!languages.is_empty()).then(|| with_choice(languages, |choice| choice.tag.clone()))
}

// Those of the first words that are shown are those of the app, unless its `Config` has them.
fn shown_among(languages: Languages) -> Shown {
    if OF_APP.get().is_empty() {
        set_of_app(languages);
    }
    with_choice(languages, |choice| Shown {
        place: choice.place,
        is_rtl: choice.is_rtl,
    })
}

fn with_choice<R>(languages: Languages, read: impl FnOnce(&Choice) -> R) -> R {
    CHOICES.with_borrow_mut(|choices| {
        let known = choices.iter().position(|choice| choice.among == languages);
        let at = known.unwrap_or_else(|| {
            choices.push(Choice::of(languages, &user::languages_of_user()));
            choices.len() - 1
        });
        read(&choices[at])
    })
}

impl Choice {
    fn of(among: Languages, of_user: &[String]) -> Self {
        let best = |most: Distance| {
            of_user.iter().find_map(|wanted| {
                let distances = among.iter().enumerate();
                let distances = distances.map(|(place, own)| (distance(wanted, own), place));
                let near = distances.filter(|(distance, _)| *distance <= most);
                let (distance, place) = near.min()?;
                let tag = if distance == Distance::OtherScript {
                    among[place]
                } else {
                    wanted
                };
                Some((place, tag.to_owned()))
            })
        };
        let (place, tag) = best(Distance::OtherRegion)
            .or_else(|| best(Distance::OtherScript))
            .unwrap_or_else(|| (0, first_there(among, of_user)));
        Self {
            among,
            place,
            tag,
            is_rtl: among.get(place).is_some_and(|own| is_right_to_left(own)),
        }
    }
}

// Days are then written as where the user lives.
fn first_there(among: Languages, of_user: &[String]) -> String {
    let language = among.first().copied().unwrap_or("en");
    let region = of_user.first().and_then(|tag| Tag::of(tag).region);
    match region.filter(|_| Tag::of(language).region.is_none()) {
        Some(region) => format!("{language}-{region}"),
        None => language.to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Distance {
    None,
    Neighbors,
    NoRegion,
    OtherRegion,
    OtherScript,
    OtherLanguage,
}

struct Tag<'a> {
    language: &'a str,
    script: &'a str,
    region: Option<&'a str>,
}

const TRADITIONAL_CHINESE: [&str; 3] = ["TW", "HK", "MO"];
const AMERICAN_ENGLISH: [&str; 6] = ["US", "PH", "PR", "GU", "VI", "AS"];
const EUROPEAN_SPANISH: [&str; 5] = ["ES", "EA", "IC", "GQ", "PH"];

impl<'a> Tag<'a> {
    fn of(tag: &'a str) -> Self {
        let mut parts = tag.split(['-', '_']);
        let language = match parts.next().unwrap_or_default() {
            "iw" => "he",
            "in" => "id",
            "ji" => "yi",
            "tl" => "fil",
            "no" => "nb",
            "mo" => "ro",
            other => other,
        };
        let is_region = |part: &&str| match part.len() {
            2 => part.bytes().all(|byte| byte.is_ascii_alphabetic()),
            3 => part.bytes().all(|byte| byte.is_ascii_digit()),
            _ => false,
        };
        let region = parts.clone().find(is_region);
        let script = parts.find(|part| part.len() == 4 && !part.as_bytes()[0].is_ascii_digit());
        let script = script.unwrap_or(match (language, region) {
            ("zh", Some(region)) if TRADITIONAL_CHINESE.contains(&region) => "Hant",
            ("zh", _) => "Hans",
            ("sr", Some("ME")) => "Latn",
            ("sr", _) => "Cyrl",
            ("pa", Some("PK")) => "Arab",
            ("pa", _) => "Guru",
            _ => "",
        });
        Self {
            language,
            script,
            region,
        }
    }

    fn is_in_first_group(&self) -> bool {
        let region = self.region.unwrap_or_default();
        match self.language {
            "en" => AMERICAN_ENGLISH.contains(&region),
            "es" => EUROPEAN_SPANISH.contains(&region),
            "pt" => region == "BR",
            _ => false,
        }
    }
}

pub(crate) fn is_written_alike(one: &str, other: &str) -> bool {
    distance(one, other) < Distance::OtherScript
}

fn distance(wanted: &str, own: &str) -> Distance {
    if wanted.eq_ignore_ascii_case(own) {
        return Distance::None;
    }
    let (wanted, own) = (Tag::of(wanted), Tag::of(own));
    if wanted.language != own.language {
        Distance::OtherLanguage
    } else if wanted.script != own.script {
        Distance::OtherScript
    } else if own.region.is_none() {
        Distance::NoRegion
    } else if wanted.region.is_some() && wanted.is_in_first_group() == own.is_in_first_group() {
        Distance::Neighbors
    } else {
        Distance::OtherRegion
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(among: Languages, of_user: &str) -> (&'static str, String) {
        let of_user: Vec<_> = of_user.split(' ').map(String::from).collect();
        let choice = Choice::of(among, &of_user);
        (among[choice.place], choice.tag)
    }

    #[test]
    fn a_user_gets_the_first_language_that_both_have() {
        let app: Languages = &["en", "pt", "ar"];
        for (of_user, language, tag) in [
            ("pt-BR en-US", "pt", "pt-BR"),
            ("de-DE ar-EG en-DE", "ar", "ar-EG"),
            ("ar", "ar", "ar"),
            ("en-GB", "en", "en-GB"),
        ] {
            assert_eq!(chosen(app, of_user), (language, tag.into()), "{of_user}");
        }
    }

    #[test]
    fn a_user_who_reads_none_of_them_gets_the_first_with_the_days_of_the_own_region() {
        assert_eq!(chosen(&["en", "pt"], "de-DE fr-DE"), ("en", "en-DE".into()));
        assert_eq!(chosen(&["ar"], "en"), ("ar", "ar".into()));
        assert_eq!(chosen(&["pt-BR"], "de-DE"), ("pt-BR", "pt-BR".into()));
    }

    #[test]
    fn a_region_gets_what_is_closest_to_it() {
        let app: Languages = &[
            "en", "en-GB", "es", "es-419", "pt-BR", "pt-PT", "zh-Hans", "zh-Hant",
        ];
        for (of_user, language) in [
            ("en-US", "en"),
            ("en-GB", "en-GB"),
            ("en-AU", "en-GB"),
            ("es-ES", "es"),
            ("es-MX", "es-419"),
            ("pt-AO", "pt-PT"),
            ("pt-BR", "pt-BR"),
            ("zh-TW", "zh-Hant"),
            ("zh-Hant-HK", "zh-Hant"),
            ("zh-CN", "zh-Hans"),
            ("zh-Hans-SG", "zh-Hans"),
        ] {
            assert_eq!(chosen(app, of_user), (language, of_user.into()));
        }
        assert_eq!(chosen(&["en", "pt-BR"], "pt-PT en-PT").0, "pt-BR");
        assert_eq!(chosen(&["en", "nb"], "no-NO").0, "nb");
        assert_eq!(chosen(&["en", "he"], "iw-IL").0, "he");
    }

    #[test]
    fn another_script_comes_after_all_that_the_user_reads() {
        assert_eq!(chosen(&["zh-Hans", "en"], "zh-TW en-TW").0, "en");
        let hans = ("zh-Hans", "zh-Hans".into());
        assert_eq!(chosen(&["en", "zh-Hans"], "zh-TW ja-TW"), hans);
    }
}
