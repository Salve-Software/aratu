//! Damaged copies of files, for the tests of the code that reads them: it may refuse them, but not
//! panic nor take long. `ARATU_DAMAGED_COPIES` sets how many copies each test makes.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::time::{Duration, Instant};

const COPIES: u64 = 2_000;
const LONGEST_READ: Duration = Duration::from_secs(5);
const NUMBERS: [u32; 10] = [
    0,
    1,
    0x7f,
    0xff,
    0x7fff,
    0xffff,
    0x7fff_ffff,
    0x8000_0000,
    0xffff_fffe,
    0xffff_ffff,
];
const WORDS: [&str; 14] = [
    "0",
    "-1",
    "1e38",
    "-1e39",
    "1e-45",
    "NaN",
    "99999999999999999999",
    ".",
    "e",
    "%",
    "<",
    "/>",
    "\"",
    "é",
];

/// Calls `read` with damaged copies of a file, the same ones every time.
pub fn read_damaged(original: &[u8], read: impl Fn(&[u8])) {
    each_copy(
        |random| damage(original.to_vec(), random),
        |copy| read(copy),
    );
}

/// Like `read_damaged`, for a text: its numbers and words change too.
pub fn read_damaged_text(original: &str, read: impl Fn(&str)) {
    let copy = |random: &mut Random| {
        let mut text = original.to_owned();
        for _ in 0..=random.below(3) {
            text = damage_text(&text, random);
        }
        text.into_bytes()
    };
    each_copy(copy, |copy| read(&String::from_utf8_lossy(copy)));
}

fn each_copy(make: impl Fn(&mut Random) -> Vec<u8>, read: impl Fn(&[u8])) {
    let copies = std::env::var("ARATU_DAMAGED_COPIES").ok();
    let copies = copies
        .and_then(|copies| copies.parse().ok())
        .unwrap_or(COPIES);
    for number in 1..=copies {
        let copy = make(&mut Random(number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1));
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| read(&copy)));
        if result.is_err() || start.elapsed() > LONGEST_READ {
            let path = std::env::temp_dir().join(format!("aratu-damaged-{number}"));
            let _ = std::fs::write(&path, &copy);
            eprintln!(
                "copy {number}, after {:?}: {}",
                start.elapsed(),
                path.display()
            );
        }
        if let Err(panic) = result {
            resume_unwind(panic);
        }
        assert!(
            start.elapsed() <= LONGEST_READ,
            "copy {number} takes too long"
        );
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit.max(1) as u64) as usize
    }
}

fn damage(mut bytes: Vec<u8>, random: &mut Random) -> Vec<u8> {
    for _ in 0..=random.below(4) {
        let at = random.below(bytes.len());
        let end = (at + 1 + random.below(16)).min(bytes.len());
        match random.below(8) {
            0 => bytes.truncate(at),
            1 => drop(bytes.drain(at..end)),
            2 => {
                let copied = bytes[at..end].to_vec();
                let place = random.below(bytes.len());
                bytes.splice(place..place, copied);
            }
            3 | 4 => write_number(&mut bytes, at, random),
            5 => bytes[at] = random.next() as u8,
            _ => bytes[at] ^= 1 << random.below(8),
        }
        if bytes.is_empty() {
            break;
        }
    }
    bytes
}

fn write_number(bytes: &mut [u8], at: usize, random: &mut Random) {
    let number = NUMBERS[random.below(NUMBERS.len())];
    let number = match random.below(4) {
        0 => number.to_le_bytes().to_vec(),
        1 => number.to_be_bytes().to_vec(),
        _ => (number as u16).to_be_bytes().to_vec(),
    };
    for (place, byte) in bytes[at..].iter_mut().zip(number) {
        *place = byte;
    }
}

fn damage_text(text: &str, random: &mut Random) -> String {
    let is_number = |letter: char| letter.is_ascii_digit() || letter == '.' || letter == '-';
    let mut words: Vec<String> = Vec::new();
    for letter in text.chars() {
        let continues = words.last().and_then(|word| word.chars().last());
        let continues = continues.is_some_and(|last| {
            (is_number(last) && is_number(letter))
                || (last.is_alphabetic() && letter.is_alphabetic())
        });
        match words.last_mut() {
            Some(word) if continues => word.push(letter),
            _ => words.push(letter.to_string()),
        }
    }
    if words.is_empty() {
        return String::new();
    }
    let at = random.below(words.len());
    let end = (at + 1 + random.below(12)).min(words.len());
    match random.below(6) {
        0 => words.truncate(at),
        1 => drop(words.drain(at..end)),
        2 => {
            let copied = words[at..end].to_vec();
            let times = 1 + random.below(200);
            for _ in 0..times {
                words.splice(at..at, copied.iter().cloned());
            }
        }
        3 => {
            let other = random.below(words.len());
            words.swap(at, other);
        }
        _ => WORDS[random.below(WORDS.len())].clone_into(&mut words[at]),
    }
    words.concat()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn the_copies_are_damaged_and_always_the_same() {
        let copies = || {
            let copies = RefCell::new(Vec::new());
            read_damaged(b"0123456789", |copy| {
                copies.borrow_mut().push(copy.to_vec());
            });
            copies.into_inner()
        };
        let first = copies();
        assert_eq!(first, copies());
        let unchanged = first.iter().filter(|copy| *copy == b"0123456789");
        assert!(unchanged.count() < first.len() / 20);
    }

    #[test]
    #[should_panic(expected = "a mistake")]
    fn a_panic_is_not_hidden() {
        read_damaged_text("<svg width='10'/>", |copy| {
            assert!(copy.contains("svg"), "a mistake");
        });
    }
}
