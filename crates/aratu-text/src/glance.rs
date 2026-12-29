//! What one look at all the bytes of a text tells, before it is cut into lines and words.

const FIRST_RTL_BYTE: u8 = 0xd6;

// A loop over bytes is made of vectors of 16, and of one step for each that is left over.
const AT_ONCE: usize = 32;
const FILLING: u8 = b'a';
const MOST_THAT_A_BYTE_COUNTS: usize = 255 / AT_ONCE * AT_ONCE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glance {
    lowest: u8,
    highest: u8,
    pub(crate) spaces: usize,
}

impl Glance {
    pub(crate) fn at(text: &str) -> Self {
        let mut all = Self {
            lowest: FILLING,
            highest: FILLING,
            spaces: 0,
        };
        let bytes = text.as_bytes();
        let (whole, rest) = bytes.split_at(bytes.len() / AT_ONCE * AT_ONCE);
        for some in whole.chunks(MOST_THAT_A_BYTE_COUNTS) {
            all.add(some);
        }
        if !rest.is_empty() {
            let mut filled = [FILLING; AT_ONCE];
            filled[..rest.len()].copy_from_slice(rest);
            all.add(&filled);
        }
        all
    }

    // Inlined where the length is known, it would be a step for each byte.
    #[inline(never)]
    fn add(&mut self, bytes: &[u8]) {
        self.lowest = bytes.iter().copied().fold(self.lowest, u8::min);
        self.highest = bytes.iter().copied().fold(self.highest, u8::max);
        let spaces = bytes.iter().map(|byte| u8::from(*byte == b' '));
        self.spaces += usize::from(spaces.fold(0, u8::wrapping_add));
    }

    pub(crate) fn is_one_line(self) -> bool {
        self.lowest > b'\r'
    }

    pub(crate) fn is_plain_ascii(self) -> bool {
        self.lowest >= b' ' && self.highest <= b'~'
    }

    pub(crate) fn may_have_rtl(self) -> bool {
        self.highest >= FIRST_RTL_BYTE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_of_any_length_is_seen_as_a_whole() {
        for length in (0..100).chain([223, 224, 225, 600]) {
            let plain = "tide ".repeat(120)[..length].to_owned();
            let seen = Glance::at(&plain);
            assert!(seen.is_one_line() && seen.is_plain_ascii() && !seen.may_have_rtl());
            assert_eq!(seen.spaces, plain.matches(' ').count());
            for at in (0..length).step_by(1 + length / 60) {
                let with =
                    |letter: &str| Glance::at(&[&plain[..at], letter, &plain[at..]].concat());
                assert!(!with("\n").is_one_line() && !with("\r").is_one_line());
                assert!(!with("\t").is_plain_ascii() && !with("é").is_plain_ascii());
                assert!(with("ש").may_have_rtl() && !with("é").may_have_rtl());
                assert_eq!(with(" ").spaces, seen.spaces + 1);
            }
        }
    }
}
