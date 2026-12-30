//! Interleaved 2 of 5: pairs of digits, of which the bars are one and the gaps between them the other.

use super::widths::is_one_module;

const DIGITS: [[u8; 5]; 10] = [
    [1, 1, 3, 3, 1],
    [3, 1, 1, 1, 3],
    [1, 3, 1, 1, 3],
    [3, 3, 1, 1, 1],
    [1, 1, 3, 1, 3],
    [3, 1, 3, 1, 1],
    [1, 3, 3, 1, 1],
    [1, 1, 1, 3, 3],
    [3, 1, 1, 3, 1],
    [1, 3, 1, 3, 1],
];
const WIDE: u8 = 3;
const NARROW_IN_PAIR: usize = 6;
const FEWEST_DIGITS: usize = 6;
const LEAST_QUIET_ZONE: f32 = 4.5;
const LEAST_WIDE_TO_NARROW: f32 = 1.35;
const MOST_WIDE_TO_WIDE: f32 = 2.2;
const MODULES_OF_PAIR: std::ops::Range<f32> = 12.0..23.0;

pub(super) fn read(quiet_zone: f32, bars: &[f32]) -> Option<String> {
    let (start, mut rest) = bars.split_first_chunk::<4>()?;
    let mut module = start.iter().sum::<f32>() / start.len() as f32;
    let is_start = start.iter().all(|width| is_one_module(*width, module));
    if !is_start || quiet_zone < LEAST_QUIET_ZONE * module {
        return None;
    }
    let mut text = String::new();
    while let Some((pair, after)) = rest.split_first_chunk::<10>()
        && MODULES_OF_PAIR.contains(&(pair.iter().sum::<f32>() / module))
        && let Some(digits) = digits_of(pair)
    {
        text.extend(digits);
        module = module.midpoint(narrow_width(*pair));
        rest = after;
    }
    let ([wide, gap, bar], after) = rest.split_first_chunk::<3>()?;
    let is_stop = wide / bar > LEAST_WIDE_TO_NARROW
        && is_one_module(*gap, module)
        && is_one_module(*bar, module)
        && after
            .first()
            .is_none_or(|zone| *zone > LEAST_QUIET_ZONE * module);
    (is_stop && text.len() >= FEWEST_DIGITS).then_some(text)
}

fn digits_of(pair: &[f32; 10]) -> Option<[char; 2]> {
    let every_second = |from: usize| [0, 2, 4, 6, 8].map(|at| pair[from + at]);
    Some([digit_of(every_second(0))?, digit_of(every_second(1))?])
}

fn narrow_width(mut pair: [f32; 10]) -> f32 {
    pair.sort_by(f32::total_cmp);
    pair[..NARROW_IN_PAIR].iter().sum::<f32>() / NARROW_IN_PAIR as f32
}

fn digit_of(widths: [f32; 5]) -> Option<char> {
    let mut order = [0, 1, 2, 3, 4];
    order.sort_by(|one, other| widths[*other].total_cmp(&widths[*one]));
    let [first, second, third, ..] = order;
    let is_clear = widths[second] > LEAST_WIDE_TO_NARROW * widths[third]
        && widths[first] < MOST_WIDE_TO_WIDE * widths[second];
    let is_same =
        |digit: &[u8; 5]| (0..5).all(|at| (digit[at] == WIDE) == (at == first || at == second));
    let digit = DIGITS.iter().position(is_same).filter(|_| is_clear)?;
    char::from_digit(digit as u32, 10)
}

pub(super) fn write(text: &str) -> Option<Vec<u8>> {
    let digits = text.chars().map(|letter| letter.to_digit(10));
    let digits = digits.map(|digit| digit.map(|digit| DIGITS[digit as usize]));
    let digits: Vec<_> = digits.collect::<Option<_>>()?;
    let (pairs, []) = digits.as_chunks::<2>() else {
        return None;
    };
    let pairs = pairs
        .iter()
        .flat_map(|[bars, gaps]| (0..5).flat_map(|at| [bars[at], gaps[at]]));
    let widths = [1; 4].into_iter().chain(pairs).chain([WIDE, 1, 1]);
    (!digits.is_empty()).then(|| widths.collect())
}
