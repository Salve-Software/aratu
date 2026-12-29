//! Versions of artifacts, in the order that Gradle has them, as their makers go by it:
//! <https://docs.gradle.org/current/userguide/dependency_versions.html#sec:version-ordering>

use std::cmp::Ordering;
use std::fmt;

const LATE_WORDS: [&str; 6] = ["rc", "snapshot", "final", "ga", "release", "sp"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Version(String);

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part<'a> {
    Dev,
    Word(&'a str),
    Late(usize),
    Number(u64),
}

impl<'a> Part<'a> {
    fn of(text: &'a str) -> Self {
        if text.starts_with(|first: char| first.is_ascii_digit()) {
            return Self::Number(text.parse().unwrap_or(u64::MAX));
        }
        let is = |word: &str| word.eq_ignore_ascii_case(text);
        match LATE_WORDS.iter().position(|word| is(word)) {
            Some(place) => Self::Late(place),
            None if is("dev") => Self::Dev,
            None => Self::Word(text),
        }
    }
}

impl Version {
    // `1.2`, or `[1.2]`, which means that no other one will do.
    pub(super) fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let alone = text
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'));
        let version = alone.unwrap_or(text).trim();
        let is_one = !version.is_empty() && !version.contains([',', '[', '(', '$']);
        is_one.then(|| Self(version.into()))
    }

    fn parts(&self) -> Vec<Part<'_>> {
        let mut parts = Vec::new();
        for mut word in self.0.split(['.', '-', '_', '+']) {
            while let Some(first) = word.chars().next() {
                let is_other = |letter: char| letter.is_ascii_digit() != first.is_ascii_digit();
                let (part, rest) = word.split_at(word.find(is_other).unwrap_or(word.len()));
                parts.push(Part::of(part));
                word = rest;
            }
        }
        parts
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct End {
    version: Version,
    is_in: bool,
}

// `[1.0,2.0)`, or some of these with a comma between them. A side that is left out has no end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Range(Vec<[Option<End>; 2]>);

impl Range {
    pub(super) fn read(text: &str) -> Option<Self> {
        let mut spans = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let end = rest.find([']', ')'])?;
            let (span, after) = rest.split_at(end + 1);
            let is_in = [span.starts_with('['), span.ends_with(']')];
            let inside = span.strip_prefix(['[', '('])?.strip_suffix([']', ')'])?;
            let (from, to) = inside.split_once(',')?;
            let end = |text: &str, is_in| Version::read(text).map(|version| End { version, is_in });
            spans.push([end(from, is_in[0]), end(to, is_in[1])]);
            let after = after.trim_start();
            rest = after.strip_prefix(',').unwrap_or(after).trim_start();
        }
        (!spans.is_empty()).then_some(Self(spans))
    }

    fn has(&self, version: &Version) -> bool {
        let is_within = |end: &Option<End>, side: Ordering| {
            end.as_ref().is_none_or(|end| {
                let order = version.cmp(&end.version);
                order == side || end.is_in && order.is_eq()
            })
        };
        self.0
            .iter()
            .any(|[from, to]| is_within(from, Ordering::Greater) && is_within(to, Ordering::Less))
    }

    pub(super) fn latest_of(&self, versions: impl IntoIterator<Item = Version>) -> Option<Version> {
        versions.into_iter().filter(|it| self.has(it)).max()
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let (one, two) = (self.parts(), other.parts());
        let mut orders = one.iter().zip(&two).map(|(one, two)| one.cmp(two));
        let by_the_same_parts = orders.find(|order| order.is_ne());
        by_the_same_parts.unwrap_or_else(|| match (one.get(two.len()), two.get(one.len())) {
            (Some(Part::Number(_)), _) => Ordering::Greater,
            (Some(_), _) => Ordering::Less,
            (_, Some(Part::Number(_))) => Ordering::Less,
            (_, Some(_)) => Ordering::Greater,
            (None, None) => self.0.cmp(&other.0),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::read(text).expect("a version")
    }

    #[test]
    fn versions_are_in_the_order_of_gradle() {
        let in_order = [
            "1.0-dev",
            "1.0-ALPHA",
            "1.0-alpha",
            "1.0-alpha02",
            "1.0-zeta",
            "1.0-RC",
            "1.0-rc1",
            "1.0-snapshot",
            "1.0-final",
            "1.0-ga",
            "1.0-release",
            "1.0-sp",
            "1.0",
            "1.0.0",
            "1.0.1",
            "1.0.10",
            "1.1",
            "9999.0-empty-to-avoid-conflict-with-guava",
        ];
        for pair in in_order.windows(2) {
            let [one, two] = [pair[0], pair[1]].map(version);
            assert!(one < two, "{one} < {two}");
        }
        assert!(version("33.0.0-android") < version("33.0.0-jre"));
        assert!(version("18.10.0") > version("18.9.0"));
    }

    #[test]
    fn one_version_is_no_range() {
        for text in ["18.0.0", "[18.0.0]", " [ 18.0.0 ] "] {
            assert_eq!(version(text).to_string(), "18.0.0");
            assert_eq!(Range::read(text), None);
        }
        for nothing in ["", "[]", "[1.0,2.0)", "(,1.0)", "${tides.version}"] {
            assert_eq!(Version::read(nothing), None);
        }
        for nothing in ["1.0,2.0", "[1.0,2.0", "[1.0;2.0]", "[,]x"] {
            assert_eq!(Range::read(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn a_range_has_the_versions_between_its_ends() {
        let latest = |range: &str| {
            let known = ["1.0", "1.1", "1.2-beta1", "1.2", "1.3", "2.0"].map(version);
            let range = Range::read(range).expect(range);
            range.latest_of(known).map(|version| version.to_string())
        };
        for (range, version) in [
            ("[1.0, 1.2.99]", Some("1.2")),
            ("[1.0,2.0)", Some("1.3")),
            ("[1.0,2.0]", Some("2.0")),
            ("(,1.1)", Some("1.0")),
            ("(1.3,)", Some("2.0")),
            ("(2.0,)", None),
            ("(,1.1),(1.1,1.2),(1.2,1.3)", Some("1.2-beta1")),
        ] {
            assert_eq!(latest(range).as_deref(), version, "{range}");
        }
    }
}
