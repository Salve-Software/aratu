//! Line break opportunities (UAX #14), with a fast path for plain ASCII and Latin text.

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
const QUOTES: u16 = 16;
const OTHER: u16 = 32;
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
            b'"' | b'\'' => QUOTES,
            _ => OTHER,
        };
        byte += 1;
    }
    kinds
};

fn is_plain(byte: u8) -> bool {
    matches!(byte, b' '..=b'~' | 0x80..=0xbf | 0xc3..=0xc9 | 0xce..=0xd1)
}

pub(crate) fn segments(line: &str, mut each: impl FnMut(Segment)) {
    let all = |bytes: &[u8]| bytes.iter().fold(true, |all, byte| all & is_plain(*byte));
    match line.as_bytes().chunks(32).all(all) {
        true => plain_segments(line, each),
        false => {
            let mut start = 0;
            for (end, _) in unicode_linebreak::linebreaks(line) {
                if !joins_punctuation(line, end) {
                    let solid = line[start..end].trim_end_matches(char::is_whitespace);
                    let blank = start + solid.len();
                    each(Segment {
                        start,
                        blank_start: blank,
                        end,
                    });
                    start = end;
                }
            }
        }
    }
}

fn plain_segments(line: &str, mut each: impl FnMut(Segment)) {
    let (mut start, mut blank, mut last) = (0, 0, 0);
    for (at, byte) in line.bytes().enumerate() {
        if byte == b' ' {
            continue;
        }
        let kind = BYTE_KINDS[usize::from(byte)];
        let is_joined = match at == blank {
            true => kind & (last >> BREAK_SHIFT) == 0,
            false => {
                kind & NO_BREAK_BEFORE != 0
                    || last & NO_BREAK_AFTER != 0
                    || kind & NO_BREAK_AFTER != 0 && last & QUOTES != 0
            }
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

fn joins_punctuation(line: &str, at: usize) -> bool {
    if at == 0 || at >= line.len() {
        return false;
    }
    let before = line[..at].chars().next_back();
    let after = line[at..].chars().next();
    let around = before.zip(after);
    around.is_some_and(|(a, b)| a.is_ascii_punctuation() && b.is_ascii_punctuation())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by_unicode(line: &str) -> Vec<Segment> {
        let mut parts = Vec::new();
        let mut start = 0;
        for (end, _) in unicode_linebreak::linebreaks(line) {
            if !joins_punctuation(line, end) {
                let blank = start + line[start..end].trim_end_matches(' ').len();
                parts.push(Segment {
                    start,
                    blank_start: blank,
                    end,
                });
                start = end;
            }
        }
        parts
    }

    fn quickly(line: &str) -> Vec<Segment> {
        let mut parts = Vec::new();
        plain_segments(line, |part| parts.push(part));
        parts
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
