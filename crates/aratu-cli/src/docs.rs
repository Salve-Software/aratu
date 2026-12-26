//! Prints the documentation of this version, for who writes an app without the sources at hand.

use std::io::{self, Write};

use anyhow::{Result, bail};

const GUIDE: &str = include_str!("../../../docs/GUIDE.md");
const API: &str = include_str!("../../../docs/API.md");
const FIRST_OF_PUBLISHING: &str = "10. Build it";
const AFTER_PUBLISHING: &str = "Where to look next";
const EXAMPLE: [(&str, &str); 8] = [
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
}

pub(crate) fn print(words: &[String]) -> Result<()> {
    let topics = topics();
    let mut text = String::new();
    if words.is_empty() {
        text = index(&topics);
    }
    for word in words {
        let word = word.to_lowercase();
        let topic = topics.iter().find(|topic| topic.word == word);
        let found = topic.map_or_else(|| lines_with(&word, &topics), |topic| topic.text.clone());
        if found.is_empty() {
            bail!("nothing about {word:?}; `aratu docs` lists what there is");
        }
        text += &found;
        text.push('\n');
    }
    let _closed_early = io::stdout().write_all(text.as_bytes());
    Ok(())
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
        },
        Topic {
            word: "example",
            about: "The whole code of a small app: a list, a form, settings and their tests",
            text: files.concat(),
        },
        Topic {
            word: "publishing",
            about: "Building for the stores, and an activity of your own on Android",
            text: joined(publishing),
        },
    ];
    topics.extend(sections(API).filter_map(|(heading, text)| {
        let (word, about) = heading.split_once(": ")?;
        let text = text.to_owned();
        Some(Topic { word, about, text })
    }));
    topics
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

fn index(topics: &[Topic]) -> String {
    let mut text =
        "`aratu docs <topic>` prints one of these, and `aratu docs <word>` each line of them \
                    with a word.\n\n"
            .to_owned();
    text.extend(topics.iter().map(|topic| {
        let kilobytes = topic.text.len().div_ceil(1024);
        format!("{:15}{} ({kilobytes} KB)\n", topic.word, topic.about)
    }));
    text
}

fn lines_with(word: &str, topics: &[Topic]) -> String {
    let lines = topics.iter().flat_map(|topic| {
        let lines = topic.text.lines();
        let found = lines.filter(|line| line.to_lowercase().contains(word));
        found.map(|line| format!("{}: {}\n", topic.word, line.trim()))
    });
    lines.collect()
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
            let is_word = topic.word.chars().all(|letter| letter.is_ascii_lowercase());
            assert!(is_word, "{:?}", topic.word);
            assert!(topics[..at].iter().all(|before| before.word != topic.word));
        }
    }

    #[test]
    fn the_guide_ends_where_publishing_begins() {
        let topics = topics();
        let text_of = |word| &topics.iter().find(|topic| topic.word == word).unwrap().text;
        assert!(text_of("guide").contains("## 9. Test it"));
        assert!(text_of("guide").contains("## Where to look next"));
        assert!(!text_of("guide").contains("--store"));
        assert!(text_of("publishing").starts_with("## 10. Build it"));
        assert!(!text_of("publishing").contains("## Where to look next"));
    }

    #[test]
    fn a_word_that_is_no_topic_finds_the_lines_with_it() {
        let found = lines_with("keyboard", &topics());
        assert!(found.contains("fields: - `.keyboard(keyboard: Keyboard)`"));
        assert_eq!(lines_with("zzz", &topics()), "");
    }
}
