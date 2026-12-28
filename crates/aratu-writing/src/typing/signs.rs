//! The signs of Markdown that become what they say as they are typed.

use std::ops::Range;

use crate::line::LineKind;
use crate::mark::Mark;

const AROUND_WORDS: [(&str, Mark); 6] = [
    ("**", Mark::Bold),
    ("~~", Mark::Strike),
    ("==", Mark::Highlight),
    ("*", Mark::Italic),
    ("_", Mark::Italic),
    ("`", Mark::Code),
];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Signed {
    pub(super) mark: Mark,
    pub(super) sign: usize,
    pub(super) words: Range<usize>,
}

pub(super) fn kind_of_line(signs: &str) -> Option<LineKind> {
    Some(match signs {
        "#" => LineKind::Heading(1),
        "##" => LineKind::Heading(2),
        "###" => LineKind::Heading(3),
        "-" | "*" | "\u{2022}" => LineKind::Bullet,
        "1." | "1)" => LineKind::Number,
        "[]" | "[ ]" => LineKind::Check(false),
        "[x]" => LineKind::Check(true),
        ">" => LineKind::Quote,
        "```" => LineKind::Code,
        _ => return None,
    })
}

// The words that a sign was just put after, as before them. It is a letter inside of a word.
pub(super) fn words_with_signs(line: &str) -> Option<Signed> {
    AROUND_WORDS.into_iter().find_map(|(sign, mark)| {
        let rest = line.strip_suffix(sign)?;
        let start = rest.rfind(sign)?;
        let words = start + sign.len()..rest.len();
        let before = line[..start].chars().next_back();
        let is_free = before.is_none_or(|last| !last.is_alphanumeric() && !sign.contains(last));
        let is_no_end = |letter: char| letter.is_whitespace() || sign.contains(letter);
        let inside = &line[words.clone()];
        let has_words =
            !inside.is_empty() && !inside.starts_with(is_no_end) && !inside.ends_with(is_no_end);
        (is_free && has_words).then_some(Signed {
            mark,
            sign: sign.len(),
            words,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_around_words_are_a_style_and_others_are_letters() {
        for (line, wanted) in [
            ("a **bold**", Some((Mark::Bold, "bold"))),
            ("*two words*", Some((Mark::Italic, "two words"))),
            ("(_so_", Some((Mark::Italic, "so"))),
            ("~~old~~", Some((Mark::Strike, "old"))),
            ("==new==", Some((Mark::Highlight, "new"))),
            ("say `x*y`", Some((Mark::Code, "x*y"))),
            ("**bold*", None),
            ("2*3*", None),
            ("2 * 3 *", None),
            ("snake_case_", None),
            ("****", None),
            ("a == b ==", None),
            ("``", None),
        ] {
            let found = words_with_signs(line).map(|it| (it.mark, &line[it.words]));
            assert_eq!(found, wanted, "{line}");
        }
    }
}
