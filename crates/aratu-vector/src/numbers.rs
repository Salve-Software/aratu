//! Numbers as SVG writes them, one against the other when nothing has to be between.

/// Reads a list of numbers, letters and flags from its start.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn take_if(&mut self, is: impl Fn(u8) -> bool) -> Option<u8> {
        let byte = self.peek().filter(|byte| is(*byte))?;
        self.at += 1;
        Some(byte)
    }

    /// Goes over what may be between two numbers.
    pub(crate) fn skip(&mut self) {
        while self
            .take_if(|byte| byte.is_ascii_whitespace() || byte == b',')
            .is_some()
        {}
    }

    pub(crate) fn is_over(&mut self) -> bool {
        self.skip();
        self.peek().is_none()
    }

    /// The next letter, unless something else comes first.
    pub(crate) fn letter(&mut self) -> Option<u8> {
        self.skip();
        self.take_if(|byte| byte.is_ascii_alphabetic())
    }

    /// A 0 or a 1, which may have a number right after it.
    pub(crate) fn flag(&mut self) -> Option<bool> {
        self.skip();
        self.take_if(|byte| matches!(byte, b'0' | b'1'))
            .map(|byte| byte == b'1')
    }

    pub(crate) fn number(&mut self) -> Option<f32> {
        self.skip();
        let start = self.at;
        let negative = self.take_if(|byte| matches!(byte, b'+' | b'-')) == Some(b'-');
        let (mut value, mut digits, mut power) = (0.0_f64, 0, 0);
        let mut past_point = false;
        loop {
            if let Some(digit) = self.take_if(|byte| byte.is_ascii_digit()) {
                value = value * 10.0 + f64::from(digit - b'0');
                digits += 1;
                power -= i32::from(past_point);
            } else if past_point || self.take_if(|byte| byte == b'.').is_none() {
                break;
            } else {
                past_point = true;
            }
        }
        if digits == 0 {
            self.at = start;
            return None;
        }
        power += self.exponent().unwrap_or(0);
        let value = value * 10.0_f64.powi(power);
        Some(if negative { -value } else { value } as f32)
    }

    /// An `e` and a whole number after it; one with none is the start of a unit.
    fn exponent(&mut self) -> Option<i32> {
        let start = self.at;
        self.take_if(|byte| matches!(byte, b'e' | b'E'))?;
        let negative = self.take_if(|byte| matches!(byte, b'+' | b'-')) == Some(b'-');
        let mut value = None;
        while let Some(digit) = self.take_if(|byte| byte.is_ascii_digit()) {
            let digit = i32::from(digit - b'0');
            value = Some((value.unwrap_or(0) * 10 + digit).min(99));
        }
        let Some(value) = value else {
            self.at = start;
            return None;
        };
        Some(if negative { -value } else { value })
    }

    /// So many numbers, or nothing when there are fewer.
    pub(crate) fn numbers<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut numbers = [0.0; N];
        for number in &mut numbers {
            *number = self.number()?;
        }
        Some(numbers)
    }
}

/// The number a text starts with, whatever its unit.
pub(crate) fn first(text: &str) -> Option<f32> {
    Reader::new(text).number()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_stand_against_each_other() {
        let mut reader = Reader::new(" 1-2.5.5,+3e2 -.25E-1  7em 4e");
        let mut read = Vec::new();
        while let Some(number) = reader.number() {
            read.push(number);
        }
        assert_eq!(read, [1.0, -2.5, 0.5, 300.0, -0.025, 7.0]);
        assert_eq!((reader.letter(), reader.letter()), (Some(b'e'), Some(b'm')));
        assert_eq!((reader.number(), reader.is_over()), (Some(4.0), false));
        assert_eq!(first("24px"), Some(24.0));
        assert_eq!(first("-"), None);
    }

    #[test]
    fn a_flag_takes_one_digit() {
        let mut reader = Reader::new("1 01.5");
        assert_eq!((reader.flag(), reader.flag()), (Some(true), Some(false)));
        assert_eq!((reader.number(), reader.is_over()), (Some(1.5), true));
        assert_eq!(Reader::new("2").flag(), None);
    }

    #[test]
    fn numbers_are_as_near_as_the_standard_library_reads_them() {
        for text in [
            "0.1",
            "12.345678",
            "0.000123",
            "1e-7",
            "98765.4321",
            "3.40e10",
        ] {
            let (ours, theirs) = (first(text), text.parse::<f32>().ok());
            assert_eq!(ours, theirs, "{text}");
        }
    }
}
