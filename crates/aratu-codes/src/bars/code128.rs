//! Code 128: any letters, each of three bars and three gaps.

use super::widths::{is_like, nearest};

pub(super) const SYMBOLS: [[u8; 6]; 106] = {
    const WIDTHS: &[u8] =
        b"212222222122222221121223121322131222122213122312132212221213221312231212\
        112232122132122231113222123122123221223211221132221231213212223112312131311222321122321221\
        312212322112322211212123212321232121111323131123131321112313132113132311211313231113231311\
        112133112331132131113123113321133121313121211331231131213113213311213131311123311321331121\
        312113312311332111314111221411431111111224111422121124121421141122141221112214112412122114\
        122411142112142211241211221114413111241112134111111242121142121241114212124112124211411212\
        421112421211212141214121412121111143111341131141114113114311411113411311113141114131311141\
        411131211412211214211232";
    let mut symbols = [[0; 6]; 106];
    let mut at = 0;
    while at < WIDTHS.len() {
        symbols[at / 6][at % 6] = WIDTHS[at] - b'0';
        at += 1;
    }
    symbols
};
const STOP: [u8; 7] = [2, 3, 3, 1, 1, 1, 2];
const TO_C: usize = 99;
const TO_B: usize = 100;
const TO_A: usize = 101;
const SHIFT: usize = 98;
const SEPARATOR: usize = 102;
const START_A: usize = 103;
const START_B: usize = 104;
const START_C: usize = 105;
const GROUP_SEPARATOR: char = '\u{1d}';
const MODULES_IN_SYMBOL: f32 = 11.0;
const MOST_DIFFERENCE: f32 = 3.2;
const LEAST_QUIET_ZONE: f32 = 6.0;
const FEWEST_DIGITS_IN_PAIRS: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum Set {
    CapitalsAndControls,
    Letters,
    PairsOfDigits,
}

pub(super) fn read(quiet_zone: f32, bars: &[f32]) -> Option<String> {
    let (start, mut rest) = bars.split_first_chunk::<6>()?;
    let mut width = start.iter().sum::<f32>();
    let is_quiet = |zone: f32, width: f32| zone > LEAST_QUIET_ZONE * width / MODULES_IN_SYMBOL;
    if !is_quiet(quiet_zone, width) {
        return None;
    }
    let starts = SYMBOLS[START_A..].iter().copied();
    let mut values = vec![START_A + nearest(start, starts, MOST_DIFFERENCE)?];
    loop {
        let is_stop = rest.split_first_chunk::<7>().is_some_and(|(stop, after)| {
            let is_last = after.first().is_none_or(|zone| is_quiet(*zone, width));
            is_last && is_like(stop, STOP, MOST_DIFFERENCE)
        });
        if is_stop {
            break;
        }
        let (symbol, after) = rest.split_first_chunk::<6>()?;
        let width_before = std::mem::replace(&mut width, symbol.iter().sum());
        if !(0.8..1.25).contains(&(width / width_before)) {
            return None;
        }
        values.push(nearest(
            symbol,
            SYMBOLS[..START_A].iter().copied(),
            MOST_DIFFERENCE,
        )?);
        rest = after;
    }
    let check = values.pop()?;
    (values.len() > 1 && checksum(&values) == check).then(|| text_of(&values))
}

fn checksum(values: &[usize]) -> usize {
    let weighted = values
        .iter()
        .enumerate()
        .map(|(at, value)| value * at.max(1));
    weighted.sum::<usize>() % 103
}

fn text_of(values: &[usize]) -> String {
    let mut set = match values[0] {
        START_A => Set::CapitalsAndControls,
        START_B => Set::Letters,
        _ => Set::PairsOfDigits,
    };
    let mut text = String::new();
    let mut shifted = None;
    for (at, value) in values.iter().enumerate().skip(1) {
        let ascii = |offset: usize| char::from((value + offset) as u8);
        match (shifted.take().unwrap_or(set), *value) {
            (_, SEPARATOR) if at == 1 => {}
            (_, SEPARATOR) => text.push(GROUP_SEPARATOR),
            (Set::PairsOfDigits | Set::CapitalsAndControls, TO_B) => set = Set::Letters,
            (Set::PairsOfDigits | Set::Letters, TO_A) => set = Set::CapitalsAndControls,
            (Set::PairsOfDigits, pair) => {
                text.extend([pair / 10, pair % 10].map(|digit| char::from(b'0' + digit as u8)));
            }
            (_, TO_C) => set = Set::PairsOfDigits,
            (Set::CapitalsAndControls, SHIFT) => shifted = Some(Set::Letters),
            (Set::Letters, SHIFT) => shifted = Some(Set::CapitalsAndControls),
            (Set::CapitalsAndControls, 64..96) => text.push(char::from(*value as u8 - 64)),
            (_, 0..96) => text.push(ascii(32)),
            _ => {}
        }
    }
    text
}

pub(super) fn write(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !bytes.iter().all(|byte| (32..128).contains(byte)) {
        return None;
    }
    let mut values = Vec::with_capacity(bytes.len() + 3);
    let mut set = Set::Letters;
    let mut rest = bytes;
    while let [first, others @ ..] = rest {
        let digits = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
        let begins_pairs = digits >= FEWEST_DIGITS_IN_PAIRS && digits.is_multiple_of(2);
        if set == Set::PairsOfDigits && digits < 2 {
            values.push(TO_B);
            set = Set::Letters;
        } else if set == Set::Letters && begins_pairs {
            values.push(if values.is_empty() { START_C } else { TO_C });
            set = Set::PairsOfDigits;
        } else if values.is_empty() {
            values.push(START_B);
        }
        let digit = |byte: u8| usize::from(byte - b'0');
        if let (Set::PairsOfDigits, [second, others @ ..]) = (set, others) {
            values.push(digit(*first) * 10 + digit(*second));
            rest = others;
        } else {
            values.push(usize::from(*first) - 32);
            rest = others;
        }
    }
    values.push(checksum(&values));
    let symbols = values.iter().flat_map(|value| SYMBOLS[*value]);
    Some(symbols.chain(STOP).collect())
}
