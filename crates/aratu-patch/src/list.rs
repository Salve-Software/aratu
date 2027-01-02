//! Which patches there are for a build of an app. It is a text at the address of the app, beside the patches.

use std::str::FromStr;

use crate::Damaged;
use crate::key::{Key, NotSigned, Purpose, bytes_of, digits_of};

const TITLE: &str = "aratu updates";
const SIGNATURE: &str = "signature ";
const URGENT: &str = "urgent";

/// The patches for one build, the last one of which comes last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct List {
    pub build: Vec<u8>,
    /// When it was made, in seconds. An app takes none that is older than the last.
    pub made: u64,
    pub patches: Vec<Listed>,
}

/// A patch that somebody can fetch, or could.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    pub number: u32,
    /// How many of a hundred apps take it.
    pub share: u32,
    /// Whoever has it goes back.
    pub is_withdrawn: bool,
    /// An app that is open takes it at once.
    pub is_urgent: bool,
}

impl List {
    /// The name of its file at the address of the app.
    pub fn name(build: &[u8]) -> String {
        format!("{}.txt", digits_of(build))
    }

    /// The name of the file of a patch there.
    pub fn name_of_patch(build: &[u8], number: u32) -> String {
        format!("{}-{number}.patch", digits_of(build))
    }

    /// Reads a list that is signed with the key of the app.
    pub fn open(text: &str, key: &Key) -> Result<Self, NotSigned> {
        let (content, signature) = split(text).ok_or(NotSigned)?;
        key.check(Purpose::List, content.as_bytes(), &signature)?;
        content.parse().map_err(|Damaged| NotSigned)
    }

    /// The patch for an app that is the `place`th of a hundred, but for those that broke it. An app without a place
    /// is that of somebody who tries each of them first.
    pub fn best(&self, place: Option<u32>, broke: &[u32]) -> Option<u32> {
        let is_for_it = |patch: &&Listed| {
            let is_shared = place.is_none_or(|place| place < patch.share);
            is_shared && !patch.is_withdrawn && !broke.contains(&patch.number)
        };
        let numbers = self
            .patches
            .iter()
            .filter(is_for_it)
            .map(|patch| patch.number);
        numbers.max()
    }

    /// Whether an app with the patch `from`, or with none, is to take `to` at once. A later one has what an urgent one
    /// before it changed.
    pub fn is_urgent(&self, from: Option<u32>, to: u32) -> bool {
        let is_between = |number: u32| number <= to && from.is_none_or(|from| number > from);
        let mut urgent = self.patches.iter().filter(|patch| patch.is_urgent);
        urgent.any(|patch| !patch.is_withdrawn && is_between(patch.number))
    }
}

// What a later version of the tool says beside this is passed over.
impl FromStr for List {
    type Err = Damaged;

    fn from_str(text: &str) -> Result<Self, Damaged> {
        let mut lines = text.lines();
        if lines.next() != Some(TITLE) {
            return Err(Damaged);
        }
        let mut list = Self::default();
        for line in lines {
            let words: Vec<&str> = line.split(' ').collect();
            match *words {
                ["build", build] => list.build = bytes_of(build)?,
                ["made", made] => list.made = made.parse().map_err(|_| Damaged)?,
                ["patch", number, state, ref marks @ ..] => {
                    if marks.iter().any(|mark| *mark != URGENT) {
                        continue;
                    }
                    let share = state.strip_suffix('%').map(str::parse);
                    list.patches.push(Listed {
                        number: number.parse().map_err(|_| Damaged)?,
                        share: share.transpose().map_err(|_| Damaged)?.unwrap_or(0),
                        is_withdrawn: state == "withdrawn",
                        is_urgent: !marks.is_empty(),
                    });
                }
                _ => {}
            }
        }
        Ok(list)
    }
}

fn split(text: &str) -> Option<(&str, [u8; 64])> {
    let at = text.rfind(SIGNATURE)?;
    let (content, signature) = text.split_at(at);
    let digits = signature[SIGNATURE.len()..].trim();
    Some((content, bytes_of(digits).ok()?.try_into().ok()?))
}

#[cfg(any(test, feature = "make"))]
impl List {
    fn text(&self) -> String {
        let (build, made) = (digits_of(&self.build), self.made);
        let line = |patch: &Listed| {
            let Listed { number, share, .. } = patch;
            let state = if patch.is_withdrawn {
                "withdrawn".to_owned()
            } else {
                format!("{share}%")
            };
            let mark = if patch.is_urgent { " urgent" } else { "" };
            format!("patch {number} {state}{mark}\n")
        };
        let patches: String = self.patches.iter().map(line).collect();
        format!("{TITLE}\nbuild {build}\nmade {made}\n{patches}")
    }

    /// The text of its file, signed.
    pub fn sign(&self, key: &crate::SecretKeyOfApp) -> String {
        let text = self.text();
        let signature = digits_of(&key.sign(Purpose::List, text.as_bytes()));
        format!("{text}{SIGNATURE}{signature}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SecretKeyOfApp;

    fn list(patches: &[(u32, u32, bool)]) -> List {
        let patches = patches.iter();
        List {
            build: vec![0xab, 0x01],
            made: 1_767_190_000,
            patches: patches
                .map(|&(number, share, is_withdrawn)| Listed {
                    number,
                    share,
                    is_withdrawn,
                    is_urgent: false,
                })
                .collect(),
        }
    }

    #[test]
    fn a_list_is_read_as_it_was_signed() {
        let secret = SecretKeyOfApp::generate();
        let list = list(&[(1, 0, true), (2, 100, false), (3, 10, false)]);
        let text = list.sign(&secret);
        assert!(
            text.starts_with("aratu updates\nbuild ab01\nmade 1767190000\npatch 1 withdrawn\n")
        );
        assert_eq!(List::open(&text, &secret.key()), Ok(list));
        let more = text.replace("3 10%", "3 100%");
        assert_eq!(List::open(&more, &secret.key()), Err(NotSigned));
        assert_eq!(List::open("aratu updates\n", &secret.key()), Err(NotSigned));
    }

    #[test]
    fn a_part_of_the_apps_takes_a_patch_first() {
        let list = list(&[(1, 0, true), (2, 100, false), (3, 10, false)]);
        assert_eq!(list.best(Some(9), &[]), Some(3));
        assert_eq!(list.best(Some(10), &[]), Some(2));
        assert_eq!(list.best(Some(9), &[3]), Some(2), "the last one broke it");
        assert_eq!(
            list.best(Some(9), &[2, 3]),
            None,
            "the first one is withdrawn"
        );
    }

    #[test]
    fn one_that_is_given_to_nobody_is_for_those_who_try_it_first() {
        let list = list(&[(1, 100, false), (2, 0, false), (3, 0, true)]);
        assert_eq!(list.best(Some(0), &[]), Some(1));
        assert_eq!(list.best(None, &[]), Some(2));
    }

    #[test]
    fn a_later_one_is_as_urgent_as_those_before_it() {
        let secret = SecretKeyOfApp::generate();
        let mut list = list(&[(1, 100, false), (2, 100, false), (3, 100, false)]);
        assert!(!list.is_urgent(None, 3));
        list.patches[1].is_urgent = true;
        let text = list.sign(&secret);
        assert!(text.contains("\npatch 2 100% urgent\n"), "{text}");
        let list = List::open(&text, &secret.key()).expect("a list");
        let urgent = [(None, 3), (Some(1), 2), (Some(1), 3)];
        assert!(urgent.iter().all(|(from, to)| list.is_urgent(*from, *to)));
        let calm = [(None, 1), (Some(2), 3)];
        assert!(!calm.iter().any(|(from, to)| list.is_urgent(*from, *to)));
    }

    #[test]
    fn a_later_tool_can_say_more() {
        let text = "aratu updates\nbuild ab01\nmade 5\nweather fine\npatch 4 50% ios\npatch 5 7%\n";
        let list: List = text.parse().expect("a list");
        assert_eq!(list.best(Some(0), &[]), Some(5));
        assert_eq!("something else".parse::<List>(), Err(Damaged));
    }
}
