//! EAN-13, which holds the UPC-A of North America, and EAN-8 (GS1 General Specifications).

use super::widths::{is_one_module, nearest};

const DIGITS: [[u8; 4]; 10] = [
    [3, 2, 1, 1],
    [2, 2, 2, 1],
    [2, 1, 2, 2],
    [1, 4, 1, 1],
    [1, 1, 3, 2],
    [1, 2, 3, 1],
    [1, 1, 1, 4],
    [1, 3, 1, 2],
    [1, 2, 1, 3],
    [3, 1, 1, 2],
];
// By the first digit, which of the next six are mirrored. It has no bars of its own.
const MIRRORED: [[u8; 6]; 10] = [
    [0, 0, 0, 0, 0, 0],
    [0, 0, 1, 0, 1, 1],
    [0, 0, 1, 1, 0, 1],
    [0, 0, 1, 1, 1, 0],
    [0, 1, 0, 0, 1, 1],
    [0, 1, 1, 0, 0, 1],
    [0, 1, 1, 1, 0, 0],
    [0, 1, 0, 1, 0, 1],
    [0, 1, 0, 1, 1, 0],
    [0, 1, 1, 0, 1, 0],
];
const GUARD: usize = 3;
const CENTER_GUARD: usize = 5;
const MODULES_IN_DIGIT: usize = 7;
const RUNS_IN_DIGIT: usize = 4;
const MOST_DIFFERENCE: f32 = 1.7;
const LEAST_QUIET_ZONE: f32 = 4.5;

fn mirrored([a, b, c, d]: [u8; 4]) -> [u8; 4] {
    [d, c, b, a]
}

const fn digits_on_a_side(digits: usize) -> usize {
    if digits == 13 { 6 } else { digits / 2 }
}

fn check_digit(digits: &[u8]) -> u8 {
    let weighted = digits.iter().rev().zip([3, 1].into_iter().cycle());
    let sum: u32 = weighted
        .map(|(digit, weight)| u32::from(*digit) * weight)
        .sum();
    ((10 - sum % 10) % 10) as u8
}

pub(super) fn read<const DIGITS_IN_ALL: usize>(quiet_zone: f32, bars: &[f32]) -> Option<String> {
    let side = digits_on_a_side(DIGITS_IN_ALL);
    let runs = 2 * GUARD + CENTER_GUARD + 2 * side * RUNS_IN_DIGIT;
    let modules = 2 * GUARD + CENTER_GUARD + 2 * side * MODULES_IN_DIGIT;
    let after = bars.get(runs).copied();
    let bars = bars.get(..runs)?;
    let module = bars.iter().sum::<f32>() / modules as f32;
    let is_quiet = |zone: f32| zone > LEAST_QUIET_ZONE * module;
    let is_guard = |bars: &[f32]| bars.iter().all(|width| is_one_module(*width, module));
    let (left, rest) = bars[GUARD..].split_at(side * RUNS_IN_DIGIT);
    let (center, rest) = rest.split_at(CENTER_GUARD);
    let (right, end) = rest.split_at(side * RUNS_IN_DIGIT);
    let is_framed = is_quiet(quiet_zone) && after.is_none_or(is_quiet);
    if !is_framed || ![&bars[..GUARD], center, end].into_iter().all(is_guard) {
        return None;
    }
    let mut digits = Vec::with_capacity(DIGITS_IN_ALL);
    let mut mirrors = Vec::with_capacity(side);
    for widths in left.chunks_exact(RUNS_IN_DIGIT) {
        let patterns = DIGITS.into_iter().chain(DIGITS.into_iter().map(mirrored));
        let digit = nearest(widths, patterns, MOST_DIFFERENCE)?;
        digits.push((digit % 10) as u8);
        mirrors.push((digit / 10) as u8);
    }
    for widths in right.chunks_exact(RUNS_IN_DIGIT) {
        digits.push(nearest(widths, DIGITS.into_iter(), MOST_DIFFERENCE)? as u8);
    }
    if DIGITS_IN_ALL == 13 {
        let first = MIRRORED.iter().position(|those| those[..] == mirrors)?;
        digits.insert(0, first as u8);
    } else if mirrors.contains(&1) {
        return None;
    }
    let (check, others) = digits.split_last()?;
    let text = digits.iter().map(|digit| char::from(b'0' + digit));
    (check_digit(others) == *check).then(|| text.collect())
}

pub(super) fn write<const DIGITS_IN_ALL: usize>(text: &str) -> Option<Vec<u8>> {
    let digits = text
        .chars()
        .map(|letter| letter.to_digit(10).map(|digit| digit as u8));
    let mut digits: Vec<u8> = digits.collect::<Option<_>>()?;
    if digits.len() == DIGITS_IN_ALL - 1 {
        digits.push(check_digit(&digits));
    }
    let (check, others) = digits.split_last()?;
    if digits.len() != DIGITS_IN_ALL || check_digit(others) != *check {
        return None;
    }
    let side = digits_on_a_side(DIGITS_IN_ALL);
    let (mirrors, digits) = match &digits[..] {
        [first, digits @ ..] if DIGITS_IN_ALL == 13 => (MIRRORED[usize::from(*first)], digits),
        digits => (MIRRORED[0], digits),
    };
    let pattern = |digit: u8| DIGITS[usize::from(digit)];
    let mut widths = vec![1; GUARD];
    for (digit, mirror) in digits[..side].iter().zip(mirrors) {
        let pattern = pattern(*digit);
        widths.extend(if mirror == 1 {
            mirrored(pattern)
        } else {
            pattern
        });
    }
    widths.extend([1; CENTER_GUARD]);
    widths.extend(digits[side..].iter().flat_map(|digit| pattern(*digit)));
    widths.extend([1; GUARD]);
    Some(widths)
}
