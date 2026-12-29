//! Line break opportunities (UAX #14), with a fast path for plain ASCII and Latin text.

use std::ops::Range;

use aratu_fonts::FindBreaks;

const HYPHENS: &[char] = &[
    '-', '\u{ad}', '\u{58a}', '\u{5be}', '\u{1400}', '\u{2010}', '\u{2013}', '\u{2027}',
    '\u{2e17}', '\u{2e40}',
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment {
    pub start: usize,
    pub blank_start: usize,
    pub end: usize,
}

const LETTER: u16 = 1;
const DIGIT: u16 = 2;
const NO_BREAK_BEFORE: u16 = 4;
const NO_BREAK_AFTER: u16 = 8;
const OTHER: u16 = 16;
const BREAK_SHIFT: u32 = 8;

const BYTE_KINDS: [u16; 256] = {
    let mut kinds = [0; 256];
    let mut byte = 0;
    while byte < kinds.len() {
        kinds[byte] = match byte as u8 {
            b'0'..=b'9' => DIGIT,
            b'a'..=b'z' | b'A'..=b'Z' | 0x80..=0xff => LETTER,
            b'!' | b'?' | b'}' => NO_BREAK_BEFORE | (LETTER | DIGIT) << BREAK_SHIFT,
            b'/' => NO_BREAK_BEFORE | LETTER << BREAK_SHIFT,
            b')' | b']' | b',' | b'.' | b':' | b';' => NO_BREAK_BEFORE,
            b'|' => (LETTER | DIGIT) << BREAK_SHIFT,
            b'-' => LETTER << BREAK_SHIFT,
            b'(' | b'[' | b'{' => NO_BREAK_AFTER,
            _ => OTHER,
        };
        byte += 1;
    }
    kinds
};

fn is_plain(byte: u8) -> bool {
    matches!(byte, b' '..=b'~' | 0x80..=0xbf | 0xc3..=0xc9 | 0xce..=0xd1)
}

// Thai, Lao, Burmese and Khmer: only a dictionary tells where one word ends and the next begins.
fn is_unspaced(letter: char) -> bool {
    matches!(letter, '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}')
}

pub(crate) fn segments(
    line: &str,
    is_known_as_plain: bool,
    find_breaks: Option<FindBreaks>,
    mut each: impl FnMut(Segment),
) {
    let all = |bytes: &[u8]| bytes.iter().fold(true, |all, byte| all & is_plain(*byte));
    if is_known_as_plain || line.as_bytes().chunks(32).all(all) {
        plain_segments(line, each);
        return;
    }
    let mut more_breaks = ends_of_unspaced_words(line, find_breaks);
    more_breaks.extend(spaces_after_quotes(line));
    more_breaks.sort_unstable_by_key(|between| between.start);
    let mut more_breaks = more_breaks.into_iter().peekable();
    let mut start = 0;
    for (end, _) in unicode_linebreak::linebreaks(line) {
        if joins_punctuation(line, end) {
            continue;
        }
        let blank = start + line[start..end].trim_end_matches(char::is_whitespace).len();
        while let Some(between) = more_breaks.next_if(|between| between.end < blank) {
            each(Segment {
                start,
                blank_start: between.start,
                end: between.end,
            });
            start = between.end;
        }
        each(Segment {
            start,
            blank_start: blank,
            end,
        });
        start = end;
    }
}

fn ends_of_unspaced_words(line: &str, find_breaks: Option<FindBreaks>) -> Vec<Range<usize>> {
    let find_breaks = find_breaks.filter(|_| line.contains(is_unspaced));
    let breaks = find_breaks.map_or(Vec::new(), |find_breaks| find_breaks(line));
    let between = breaks.into_iter();
    let between = between.filter(|at| is_between(line, *at, is_unspaced));
    between.map(|at| at..at).collect()
}

// Unicode 15.1 took back the rule that joined a quote and a bracket with a space between them, and
// the crate has the rules of before.
fn spaces_after_quotes(line: &str) -> impl Iterator<Item = Range<usize>> {
    let brackets = line.match_indices(['(', '[', '{']);
    brackets.filter_map(|(at, _)| {
        let before = line[..at].trim_end_matches(' ');
        let mut letters = before.chars().rev();
        let quote = letters.next()?;
        let opens = is_opening_quote(quote) && !letters.next().is_some_and(char::is_alphanumeric);
        let is_apart = before.len() < at && is_quote(quote) && !opens;
        is_apart.then_some(before.len()..at)
    })
}

fn is_quote(letter: char) -> bool {
    matches!(letter, '"' | '\'' | '»' | '’' | '”' | '›') || is_opening_quote(letter)
}

fn is_opening_quote(letter: char) -> bool {
    matches!(letter, '«' | '‘' | '“' | '‹')
}

fn plain_segments(line: &str, mut each: impl FnMut(Segment)) {
    let (mut start, mut blank, mut last) = (0, 0, 0);
    for (at, byte) in line.bytes().enumerate() {
        if byte == b' ' {
            continue;
        }
        let kind = BYTE_KINDS[usize::from(byte)];
        let is_joined = if at == blank {
            kind & (last >> BREAK_SHIFT) == 0
        } else {
            kind & NO_BREAK_BEFORE != 0 || last & NO_BREAK_AFTER != 0
        };
        if !is_joined {
            each(Segment {
                start,
                blank_start: blank,
                end: at,
            });
            start = at;
        }
        (blank, last) = (at + 1, kind);
    }
    if start < line.len() {
        each(Segment {
            start,
            blank_start: blank,
            end: line.len(),
        });
    }
}

#[derive(Default)]
pub(crate) struct HyphenJoiner {
    start: Option<usize>,
}

impl HyphenJoiner {
    pub(crate) fn join(&mut self, line: &str, segment: Segment) -> Option<Segment> {
        let start = self.start.take().unwrap_or(segment.start);
        let ends_in_hyphen = line[start..segment.end].ends_with(HYPHENS);
        if ends_in_hyphen && segment.end < line.len() {
            self.start = Some(start);
            return None;
        }
        Some(Segment { start, ..segment })
    }
}

fn joins_punctuation(line: &str, at: usize) -> bool {
    is_between(line, at, |letter| letter.is_ascii_punctuation())
}

fn is_between(line: &str, at: usize, kind: fn(char) -> bool) -> bool {
    let sides = line.split_at_checked(at);
    sides.is_some_and(|(before, after)| before.ends_with(kind) && after.starts_with(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_unicode(line: &str) -> Vec<Segment> {
        let mut parts = Vec::new();
        let mut start = 0;
        let breaks = unicode_linebreak::linebreaks(line).map(|(end, _)| end);
        let breaks = breaks.filter(|end| !joins_punctuation(line, *end));
        let mut ends: Vec<usize> = breaks.collect();
        ends.extend(spaces_after_quotes(line).map(|between| between.end));
        ends.sort_unstable();
        for end in ends {
            let blank = start + line[start..end].trim_end_matches(' ').len();
            parts.push(Segment {
                start,
                blank_start: blank,
                end,
            });
            start = end;
        }
        parts
    }

    fn quickly(line: &str) -> Vec<Segment> {
        let mut parts = Vec::new();
        plain_segments(line, |part| parts.push(part));
        parts
    }

    fn parts(line: &str, find_breaks: Option<FindBreaks>) -> Vec<&str> {
        let mut parts = Vec::new();
        segments(line, false, find_breaks, |part| {
            assert!(line[part.blank_start..part.end].trim().is_empty());
            parts.push(&line[part.start..part.end]);
        });
        assert_eq!(parts.concat(), line);
        parts
    }

    #[test]
    fn a_dictionary_breaks_words_that_have_no_space_between() {
        let every_letter: FindBreaks = |line| line.char_indices().map(|(at, _)| at).collect();
        let line = "กขค, abc漢 (ก2) ខ្ម";
        assert_eq!(parts(line, None), ["กขค, ", "abc", "漢 ", "(ก2) ", "ខ្ម"]);
        assert_eq!(
            parts(line, Some(every_letter)),
            ["ก", "ข", "ค, ", "abc", "漢 ", "(ก2) ", "ខ", "្", "ម"],
            "only between two letters of such a language"
        );
    }

    #[test]
    fn a_dictionary_is_not_asked_about_other_languages() {
        let unwanted: FindBreaks = |line| panic!("asked about {line:?}");
        for line in [
            "a crab",
            "漢字かな",
            "한국어 텍스트",
            "مرحبا بالعالم",
            "हिन्दी में",
            "👍🏽 ok",
        ] {
            assert!(!parts(line, Some(unwanted)).is_empty());
        }
    }

    #[test]
    fn a_line_may_end_between_a_quote_and_a_bracket() {
        for (line, wanted) in [
            ("a \"b\" (c)", vec!["a ", "\"b\" ", "(c)"]),
            ("a “b” (c)", vec!["a ", "“b” ", "(c)"]),
            (
                "a »b«  [c] ‘d’ {e}",
                vec!["a ", "»b«  ", "[c] ", "‘d’ ", "{e}"],
            ),
            ("a “ (c)”", vec!["a ", "“ (c)”"]),
            ("a ”(c)", vec!["a ", "”(c)"]),
        ] {
            assert_eq!(parts(line, None), wanted, "{line}");
        }
    }

    #[test]
    fn plain_lines_are_broken_where_unicode_says() {
        let visible = || (b' '..=b'~').map(char::from);
        for a in visible() {
            for b in visible() {
                for between in ["", " ", "  "] {
                    for around in ["", " ", "x", "7", "(", "\""] {
                        let line = format!("{around}{a}{between}{b}{around}");
                        assert_eq!(quickly(&line), by_unicode(&line), "{line:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn long_lines_of_any_plain_letters_are_broken_where_unicode_says() {
        let letters: Vec<char> = (' '..='\u{47f}')
            .filter(|c| c.encode_utf8(&mut [0; 4]).bytes().all(is_plain))
            .collect();
        assert!(letters.contains(&'é') && letters.contains(&'Ω') && letters.contains(&'ж'));
        let mut seed = 7_u64;
        let mut next = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % most
        };
        for _ in 0..20_000 {
            let line: String = (0..next(60))
                .map(|_| match next(4) {
                    0 => ' ',
                    1 => letters[next(95)],
                    2 => char::from(b"!?})],.:;/-|([{\"'$%+a1"[next(22)]),
                    _ => letters[next(letters.len())],
                })
                .collect();
            assert_eq!(quickly(&line), by_unicode(&line), "{line:?}");
        }
    }
}
