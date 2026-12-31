//! Prints the documentation of this version, for who writes an app without the sources at hand.

mod names;
mod samples;
mod search;

use std::io::{self, Write};

use anyhow::{Result, bail};

use samples::{CONTROLS, SCREENS};

const GUIDE: &str = include_str!("../../../docs/GUIDE.md");
const EXISTING_APP: &str = include_str!("../../../docs/EXISTING_APP.md");
const SDKS: &str = include_str!("../../../docs/SDKS.md");
const SDKS_ANDROID: &str = include_str!("../../../docs/SDKS_ANDROID.md");
const PUSH_SERVER: &str = include_str!("../../../docs/PUSH_SERVER.md");
const LIBRARIES: &str = include_str!("../../../docs/LIBRARIES.md");
const API: &str = include_str!("../../../docs/API.md");
const CHANGING_VALUES: &str = "`~f32` takes a value, a signal, or a closure that reads signals and \
runs again when they change:\n`.width(move || size.get())`. What returns nothing here returns what \
it is called on, to go on with.";
const FIRST_OF_PUBLISHING: &str = "12. Build it";
const AFTER_PUBLISHING: &str = "Where to look next";
const EXAMPLE: [(&str, &str); 9] = [
    (
        "Cargo.toml",
        include_str!("../../../examples/shopping/Cargo.toml"),
    ),
    (
        "src/main.rs",
        include_str!("../../../examples/shopping/src/main.rs"),
    ),
    (
        "src/lib.rs",
        include_str!("../../../examples/shopping/src/lib.rs"),
    ),
    (
        "src/words.rs",
        include_str!("../../../examples/shopping/src/words.rs"),
    ),
    (
        "src/store.rs",
        include_str!("../../../examples/shopping/src/store.rs"),
    ),
    (
        "src/list.rs",
        include_str!("../../../examples/shopping/src/list.rs"),
    ),
    (
        "src/item.rs",
        include_str!("../../../examples/shopping/src/item.rs"),
    ),
    (
        "src/settings.rs",
        include_str!("../../../examples/shopping/src/settings.rs"),
    ),
    (
        "src/tests.rs",
        include_str!("../../../examples/shopping/src/tests.rs"),
    ),
];

struct Topic {
    word: &'static str,
    about: &'static str,
    text: String,
    is_code: bool,
}

pub(crate) fn print(words: &[String]) -> Result<()> {
    let topics = topics();
    let text = match words {
        [] => index(&topics),
        words => said_of(words, &topics)?,
    };
    let _closed_early = io::stdout().write_all(text.as_bytes());
    Ok(())
}

// Who asks for several names wants to know how each is called, and has read the rest.
fn said_of(words: &[String], topics: &[Topic]) -> Result<String> {
    let (mut text, mut unknown) = (String::new(), Vec::new());
    for (at, word) in words.iter().enumerate() {
        if words[..at].iter().any(|told| search::is_same(told, word)) {
            continue;
        }
        let mut all = topics.iter();
        let topic = all.find(|topic| topic.word == word.to_lowercase());
        let found = match topic {
            Some(topic) => topic.text.clone(),
            None if words.len() > 1 => search::how_it_is_called(word, topics),
            None => search::all_about(word, topics),
        };
        if found.is_empty() {
            unknown.push(format!("nothing about {word:?}"));
        } else {
            text += &found;
            text.push('\n');
        }
    }
    let unknown = unknown.join(", ");
    if text.is_empty() {
        bail!("{unknown}; `aratu docs` lists what there is");
    }
    if !unknown.is_empty() {
        text = format!("{text}{unknown}\n");
    }
    Ok(text)
}

fn topics() -> Vec<Topic> {
    let (publishing, guide): (Vec<_>, Vec<_>) = {
        let mut is_publishing = false;
        sections(GUIDE).partition(|(heading, _)| {
            is_publishing |= *heading == FIRST_OF_PUBLISHING;
            is_publishing &= *heading != AFTER_PUBLISHING;
            is_publishing
        })
    };
    let joined = |sections: Vec<(&str, &str)>| sections.into_iter().map(|(_, text)| text).collect();
    let files = EXAMPLE.map(|(name, code)| format!("// {name}\n\n{code}\n"));
    let mut topics = vec![
        Topic {
            word: "guide",
            about: "How an app is made: screens, signals, storage, lists, servers, tests",
            text: joined(guide),
            is_code: false,
        },
        Topic {
            word: "example",
            about: "The whole code of a small app: a list, a form, settings and their tests",
            text: files.concat(),
            is_code: true,
        },
        Topic {
            word: "publishing",
            about: "Building for the stores",
            text: joined(publishing),
            is_code: false,
        },
        Topic {
            word: "existing-app",
            about: "A screen in an app in Swift, Java or Kotlin, and an activity of your own",
            text: EXISTING_APP.to_owned(),
            is_code: false,
        },
        Topic {
            word: "sdks",
            about: "On iOS: SDKs of others, Swift of your own, extensions and entitlements",
            text: SDKS.to_owned(),
            is_code: false,
        },
        Topic {
            word: "sdks-android",
            about: "On Android: SDKs of others, Java of your own, Firebase, the manifest and the activity",
            text: SDKS_ANDROID.to_owned(),
            is_code: false,
        },
        Topic {
            word: "push-server",
            about: "On your server: what Apple and Firebase ask for, and what is sent to them",
            text: PUSH_SERVER.to_owned(),
            is_code: false,
        },
        Topic {
            word: "libraries",
            about: "A crate for apps of Aratu: its threads, the first frame, sessions and new code",
            text: LIBRARIES.to_owned(),
            is_code: false,
        },
    ];
    topics.extend(sections(API).filter_map(|(heading, text)| {
        let (word, about) = heading.split_once(": ")?;
        Some(Topic {
            word,
            about,
            text: with_values_explained(text),
            is_code: false,
        })
    }));
    topics
}

fn with_values_explained(section: &str) -> String {
    match section.split_once("\n- `") {
        Some((first, functions)) if functions.contains('~') => {
            format!("{first}\n{CHANGING_VALUES}\n\n- `{functions}")
        }
        _ => section.to_owned(),
    }
}

fn sections(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let starts = text.match_indices("\n## ").map(|(at, _)| at + 1);
    let mut starts = std::iter::once(0).chain(starts).peekable();
    std::iter::from_fn(move || {
        let start = starts.next()?;
        let section = &text[start..starts.peek().copied().unwrap_or(text.len())];
        let heading = section.lines().next().unwrap_or("");
        Some((heading.trim_start_matches(['#', ' ']), section))
    })
}

const HOW_TO_ASK: &str = "\
`aratu docs <topic>` prints one of these, and `aratu docs <word>` all that there is about a word, as
`aratu docs keyboard`. It knows the names of other kits too, as `aratu docs VStack`. For several names,
`aratu docs persisted menu_item`, it prints only how each is called.
";

fn index(topics: &[Topic]) -> String {
    let mut text = format!("{HOW_TO_ASK}\n");
    text.extend(topics.iter().map(|topic| {
        let kilobytes = topic.text.len().div_ceil(1024);
        format!("{:15}{} ({kilobytes} KB)\n", topic.word, topic.about)
    }));
    text += "\nScreens to begin from. `aratu docs <name>` prints the code of one:\n\n";
    text.extend(
        SCREENS
            .iter()
            .map(|sample| format!("{:15}{}\n", sample.name, sample.about())),
    );
    let controls: Vec<_> = CONTROLS.iter().map(|sample| sample.name).collect();
    text + "\nAnd code with each control, printed by its name: " + &controls.join(", ") + ".\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_topic_has_a_word_of_its_own_and_a_text() {
        let topics = topics();
        assert!(topics.len() > 25);
        for (at, topic) in topics.iter().enumerate() {
            assert!(topic.text.len() > 100, "{}", topic.word);
            let is_of_word = |letter: char| letter.is_ascii_lowercase() || letter == '-';
            assert!(topic.word.chars().all(is_of_word), "{:?}", topic.word);
            assert!(topics[..at].iter().all(|before| before.word != topic.word));
        }
    }

    #[test]
    fn the_guide_ends_where_publishing_begins() {
        let topics = topics();
        let text_of = |word| &topics.iter().find(|topic| topic.word == word).unwrap().text;
        assert!(text_of("guide").contains("## 11. Show it on the home screen"));
        assert!(text_of("guide").contains("## Where to look next"));
        assert!(!text_of("guide").contains("--store"));
        assert!(text_of("publishing").starts_with("## 12. Build it"));
        assert!(!text_of("publishing").contains("## Where to look next"));
    }

    #[test]
    fn what_the_docs_say_to_print_can_be_printed() {
        let topics = topics();
        let texts = topics.iter().map(|topic| topic.text.as_str());
        let new_project = include_str!("../templates/project/AGENTS.md.txt");
        for text in texts.chain([new_project]) {
            for quote in text.split("`aratu docs ").skip(1) {
                let words = quote.split('`').next().unwrap_or("");
                let words = words.split(' ').filter(|word| !word.starts_with('<'));
                for word in words {
                    let is_topic = topics.iter().any(|topic| topic.word == word);
                    assert!(
                        is_topic || !search::all_about(word, &topics).is_empty(),
                        "{word}"
                    );
                }
            }
        }
    }

    #[test]
    fn several_names_are_told_by_how_each_is_called() {
        let said = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            said_of(&words, &topics())
        };
        let told = said(&["persisted", "menu_item", "zzz"]).expect("two of them");
        let lines: Vec<&str> = told.lines().filter(|line| !line.is_empty()).collect();
        let asks = "system: `persisted<T: Serialize + DeserializeOwned>(";
        assert!(lines[0].starts_with(asks), "{told}");
        assert!(lines[1].starts_with("components: `menu_item("), "{told}");
        assert_eq!(lines.last(), Some(&"nothing about \"zzz\""));
        assert!(!told.contains("relaunch"), "{told}");
        assert!(said(&["persisted"]).unwrap().contains("relaunch"));
        let twice = said(&["stack", "badge", "Stack"]).expect("two of them");
        assert_eq!(twice.matches("`struct Stack`").count(), 1, "{twice}");
        assert!(said(&["zzz", "yyy"]).is_err());
    }

    #[test]
    fn no_sample_has_the_name_of_a_topic() {
        let topics = topics();
        for sample in samples::all() {
            assert!(topics.iter().all(|topic| topic.word != sample.name));
        }
    }

    #[test]
    fn a_topic_says_what_a_changing_value_is_if_it_has_one() {
        let topics = topics();
        let has_it = |word| {
            let topic = topics.iter().find(|topic| topic.word == word).unwrap();
            topic.text.contains(CHANGING_VALUES)
        };
        assert!(has_it("layout") && !has_it("net"));
    }
}
