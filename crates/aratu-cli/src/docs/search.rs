//! What the topics and the samples have about a word.

use std::fmt::Write as _;

use super::{Topic, names, samples};

const MOST_LINES: usize = 40;
const TRAITS: [&str; 11] = [
    "Clone",
    "Copy",
    "Default",
    "Display",
    "Eq",
    "FromStr",
    "Hash",
    "Ord",
    "PartialEq",
    "PartialOrd",
    "Serialize",
];

pub(super) fn all_about(word: &str, topics: &[Topic]) -> String {
    let words = words_of(word);
    let is_own = !definitions(word, topics).is_empty();
    let mut found = String::new();
    for name in names::leading_from(word).iter().filter(|_| !is_own) {
        let _ = writeln!(found, "{}\n", name.told);
        for line in definitions(name.own, topics) {
            let _ = writeln!(found, "{line}");
        }
        found.push('\n');
    }
    if !words.is_empty() {
        found += &about(word, topics, |text| has_words(text, &words));
    }
    if found.is_empty() && !words.is_empty() {
        let part = word.to_lowercase();
        return about(word, topics, |text| text.to_lowercase().contains(&part));
    }
    found
}

pub(super) fn how_it_is_called(word: &str, topics: &[Topic]) -> String {
    let named = definitions(word, topics);
    if named.is_empty() {
        all_about(word, topics)
    } else {
        named.join("\n")
    }
}

pub(super) fn definitions(name: &str, topics: &[Topic]) -> Vec<String> {
    let (named, _) = lines_about(name, topics, |_| false);
    named
}

fn about(word: &str, topics: &[Topic], has_word: impl Fn(&str) -> bool) -> String {
    let mut found = String::new();
    let sample = samples::all().find(|sample| is_same(sample.name, word));
    if let Some(sample) = sample {
        let _ = writeln!(found, "{}", sample.text());
    }
    let (named, others) = lines_about(word, topics, &has_word);
    for line in &named {
        let _ = writeln!(found, "{line}");
    }
    if !named.is_empty() && !others.is_empty() {
        found.push('\n');
    }
    for line in others.iter().take(MOST_LINES) {
        let _ = writeln!(found, "{line}");
    }
    let left = others.len().saturating_sub(MOST_LINES);
    if left > 0 {
        let _ = writeln!(found, "And {left} lines more: a longer word finds fewer.");
    }
    let files = code_with(word, topics, &has_word);
    if !files.is_empty() {
        let _ = writeln!(found, "\nIn the code of {}.", files.join(", "));
    }
    found
}

// First what is called so, each with its functions, and then what else has the word.
fn lines_about(
    word: &str,
    topics: &[Topic],
    has_word: impl Fn(&str) -> bool,
) -> (Vec<String>, Vec<String>) {
    let (mut named, mut others) = (Vec::new(), Vec::new());
    for topic in topics.iter().filter(|topic| !topic.is_code) {
        let mut is_inside = false;
        for line in functions_and_sentences_of(&topic.text) {
            let is_method = line.starts_with("- `.");
            let is_named = name_of(&line).is_some_and(|name| is_same(name, word));
            is_inside = if is_method { is_inside } else { is_named };
            let told = || format!("{}: {}", topic.word, line.trim_start_matches("- "));
            if is_named || is_inside {
                named.push(told());
            } else if has_word(without_traits(&line)) {
                others.push(told());
            }
        }
    }
    (named, others)
}

fn without_traits(line: &str) -> &str {
    let is_trait = |name: &str| TRAITS.contains(&name);
    match line.rsplit_once(" `") {
        Some((before, last)) if last.trim_end_matches('`').split(" + ").all(is_trait) => before,
        _ => line,
    }
}

fn code_with(word: &str, topics: &[Topic], has_word: impl Fn(&str) -> bool) -> Vec<String> {
    let samples = samples::all().map(|sample| (sample.name, sample.code));
    let files = topics.iter().filter(|topic| topic.is_code);
    let files = files.map(|topic| (topic.word, topic.text.as_str()));
    let others = samples
        .chain(files)
        .filter(|(name, _)| !is_same(name, word));
    let with_word = others.filter(|(_, code)| has_word(code));
    with_word.map(|(name, _)| format!("`{name}`")).collect()
}

// `KeyboardDismiss` and `show_keyboard` have the word `keyboard`, and so have two keyboards.
fn has_words(text: &str, wanted: &[String]) -> bool {
    let words = words_of(text);
    let is_same = |(word, wanted): (&String, &String)| {
        word == wanted || word.strip_suffix('s') == Some(wanted)
    };
    words
        .windows(wanted.len().max(1))
        .any(|some| some.iter().zip(wanted).all(is_same))
}

fn words_of(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut was_small = false;
    for letter in text.chars() {
        let begins_one = letter.is_uppercase() && was_small;
        if begins_one || !letter.is_alphanumeric() {
            words.push(String::new());
        }
        was_small = letter.is_lowercase() || letter.is_numeric();
        if let Some(word) = words.last_mut().filter(|_| letter.is_alphanumeric()) {
            word.extend(letter.to_lowercase());
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn functions_and_sentences_of(text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut paragraph = String::new();
    let mut is_code = false;
    for line in text.lines().chain([""]) {
        let is_fence = line.starts_with("```");
        is_code ^= is_fence;
        let is_whole = line.starts_with("- ") || line.starts_with('|');
        if line.is_empty() || is_fence || is_whole || line.starts_with('#') {
            let sentences = paragraph.split_inclusive(". ").map(str::trim);
            lines.extend(sentences.filter(|line| !line.is_empty()).map(str::to_owned));
            paragraph.clear();
        }
        if is_whole && !is_code {
            lines.push(line.split_whitespace().collect::<Vec<_>>().join(" "));
        } else if !is_code && !is_fence && !line.starts_with('#') {
            paragraph.push_str(line.trim());
            paragraph.push(' ');
        }
    }
    lines
}

fn name_of(line: &str) -> Option<&str> {
    let code = line.strip_prefix("- `")?.trim_start_matches('.');
    let mut words = code.split(|letter: char| !letter.is_alphanumeric() && letter != '_');
    match words.next()? {
        "async" | "struct" | "enum" | "trait" => words.next(),
        name => Some(name),
    }
}

pub(super) fn is_same(name: &str, word: &str) -> bool {
    let word = squeezed(word);
    !word.is_empty() && squeezed(name) == word
}

fn squeezed(name: &str) -> String {
    let letters = name.chars().filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::super::topics;
    use super::*;

    #[test]
    fn what_is_called_so_comes_first_with_its_functions() {
        let found = all_about("Stack", &topics());
        let lines: Vec<_> = found.lines().collect();
        assert!(lines[0].starts_with("screens: `stack<"), "{}", lines[0]);
        assert!(lines[1].starts_with("screens: `struct Stack"));
        assert!(lines[2].starts_with("screens: `Stack::new"));
        let push = lines
            .iter()
            .position(|line| line.contains("`.push("))
            .unwrap();
        let other = lines
            .iter()
            .position(|line| line.contains("`has_way_back"))
            .unwrap();
        assert!(push < other);
    }

    #[test]
    fn a_control_has_its_code_and_all_that_it_can_do() {
        let found = all_about("text-field", &topics());
        assert!(found.starts_with("// text_field.rs\n"));
        assert!(found.contains("components: `text_field(value: Signal<String>) -> TextField`"));
        assert!(found.contains("components: `.secure()`"));
        assert!(!found.contains("components: `button("));
    }

    #[test]
    fn a_word_finds_whole_sentences_and_the_code_that_has_it() {
        let found = all_about("respond_with", &topics());
        assert!(found.contains("net: In a test, `respond_with` answers for the server.\n"));
        let code = "\nIn the code of `chat_test`, `example`.\n";
        assert!(found.ends_with(code), "{found}");
        assert_eq!(all_about("zzz", &topics()), "");
    }

    #[test]
    fn a_word_is_found_in_names_and_not_in_other_words() {
        let found = all_about("form", &topics());
        assert!(!found.contains("platform") && !found.contains("Format"));
        let found = all_about("keyboard", &topics());
        assert!(found.contains("`show_keyboard()`") && found.contains("`enum KeyboardDismiss"));
        assert!(all_about("keyboar", &topics()).contains("`show_keyboard()`"));
    }

    #[test]
    fn a_type_says_what_it_is_but_is_not_found_by_that() {
        let found = all_about("Date", &topics());
        let is = "`Copy + Ord + Hash + Display + FromStr + Serialize`";
        assert!(found.lines().next().is_some_and(|line| line.ends_with(is)));
        let found = all_about("copy", &topics());
        assert!(found.contains("system: `copy(text: &str)`"), "{found}");
        assert!(!found.contains("`struct Date`"), "{found}");
    }

    #[test]
    fn a_word_that_is_everywhere_does_not_print_everything() {
        let found = all_about("signal", &topics());
        assert!(found.lines().count() < 80);
        assert!(found.contains(" lines more: a longer word finds fewer."));
    }
}
