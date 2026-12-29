//! Addresses that somebody types or pastes, which become links.

use std::ops::Range;

const BEGINNINGS: [&str; 2] = ["https://", "http://"];
const ENDS_OF_A_SENTENCE: [char; 11] = ['.', ',', ';', ':', '!', '?', '\'', '"', '*', '_', '~'];

// The signs after an address belong to the sentence, as a parenthesis does that began before it.
fn without_signs_after(address: &str) -> &str {
    let count = |sign: char| address.matches(sign).count();
    let mut of_the_sentence = count(')').saturating_sub(count('('));
    let mut rest = address;
    loop {
        let shorter = match rest.strip_suffix(')') {
            Some(before) if of_the_sentence > 0 => {
                of_the_sentence -= 1;
                before
            }
            _ => rest.trim_end_matches(ENDS_OF_A_SENTENCE),
        };
        if shorter.len() == rest.len() {
            return rest;
        }
        rest = shorter;
    }
}

pub(crate) fn begins_with_address(text: &str) -> bool {
    BEGINNINGS
        .iter()
        .any(|beginning| text.starts_with(beginning))
}

pub(crate) fn address_in(word: &str) -> Option<Range<usize>> {
    let starts = BEGINNINGS
        .iter()
        .filter_map(|beginning| Some((word.find(beginning)?, beginning.len())));
    let (start, least) = starts.min()?;
    let address = without_signs_after(&word[start..]);
    (address.len() > least).then(|| start..start + address.len())
}

pub(crate) fn is_address(text: &str) -> bool {
    !text.contains(char::is_whitespace) && address_in(text) == Some(0..text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_ends_before_the_signs_of_its_sentence() {
        for (word, wanted) in [
            ("https://a.b/c", "https://a.b/c"),
            ("(http://a.b/c?d=e).", "http://a.b/c?d=e"),
            ("https://a.b/c_(d),", "https://a.b/c_(d)"),
            ("\"https://a.b/\"!", "https://a.b/"),
        ] {
            assert_eq!(address_in(word).map(|range| &word[range]), Some(wanted));
        }
        for word in ["https://", "http://.", "a.b", "", "https"] {
            assert_eq!(address_in(word), None, "{word}");
        }
        assert!(is_address("https://a.b") && !is_address("https://a.b.") && !is_address("at a.b"));
    }
}
