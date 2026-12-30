//! Reed-Solomon codes over the field with 256 elements.

const POLYNOMIAL: u16 = 0x11d;
const POWERS: [u8; 510] = powers();
const LOGARITHMS: [u8; 256] = logarithms();

const fn powers() -> [u8; 510] {
    let mut powers = [0; 510];
    let (mut value, mut at) = (1_u16, 0);
    while at < 255 {
        powers[at] = value as u8;
        powers[at + 255] = value as u8;
        value <<= 1;
        if value > 255 {
            value ^= POLYNOMIAL;
        }
        at += 1;
    }
    powers
}

const fn logarithms() -> [u8; 256] {
    let mut logarithms = [0; 256];
    let mut at = 0;
    while at < 255 {
        logarithms[powers()[at] as usize] = at as u8;
        at += 1;
    }
    logarithms
}

fn times(one: u8, other: u8) -> u8 {
    if one == 0 || other == 0 {
        return 0;
    }
    let [one, other] = [one, other].map(|value| usize::from(LOGARITHMS[usize::from(value)]));
    POWERS[one + other]
}

fn over(value: u8, by: u8) -> u8 {
    times(
        value,
        POWERS[255 - usize::from(LOGARITHMS[usize::from(by)])],
    )
}

fn evaluate(polynomial: &[u8], at: u8) -> u8 {
    let highest_first = polynomial.iter().rev();
    highest_first.fold(0, |value, term| times(value, at) ^ term)
}

pub(super) fn parity_of(data: &[u8], count: usize) -> Vec<u8> {
    let mut divisor = vec![0; count];
    divisor[count - 1] = 1;
    for root in &POWERS[..count] {
        for at in 0..count {
            let next = divisor.get(at + 1).copied().unwrap_or(0);
            divisor[at] = times(divisor[at], *root) ^ next;
        }
    }
    let mut rest = vec![0; count];
    for byte in data {
        let factor = byte ^ rest[0];
        rest.rotate_left(1);
        rest[count - 1] = 0;
        for (rest, term) in rest.iter_mut().zip(&divisor) {
            *rest ^= times(*term, factor);
        }
    }
    rest
}

pub(super) fn repair(block: &mut [u8], parity: usize) -> Option<()> {
    let syndrome = |root: &u8| block.iter().fold(0, |sum, byte| times(sum, *root) ^ byte);
    let syndromes: Vec<u8> = POWERS[..parity].iter().map(syndrome).collect();
    if syndromes.iter().all(|syndrome| *syndrome == 0) {
        return Some(());
    }
    let locator = error_locator(&syndromes);
    let errors = locator.len() - 1;
    if errors * 2 > parity {
        return None;
    }
    let mut evaluator = vec![0; parity];
    for (at, term) in evaluator.iter_mut().enumerate() {
        let pairs = locator.iter().zip(syndromes[..=at].iter().rev());
        *term = pairs.fold(0, |sum, (one, other)| sum ^ times(*one, *other));
    }
    let mut derivative = locator[1..].to_vec();
    derivative
        .iter_mut()
        .skip(1)
        .step_by(2)
        .for_each(|term| *term = 0);
    let last = block.len() - 1;
    let mut repaired = 0;
    for (at, byte) in block.iter_mut().enumerate() {
        let position = POWERS[(last - at) % 255];
        let inverse = over(1, position);
        if evaluate(&locator, inverse) == 0 {
            let slope = evaluate(&derivative, inverse);
            if slope == 0 {
                return None;
            }
            *byte ^= times(position, over(evaluate(&evaluator, inverse), slope));
            repaired += 1;
        }
    }
    (repaired == errors).then_some(())
}

// Berlekamp-Massey.
fn error_locator(syndromes: &[u8]) -> Vec<u8> {
    let (mut locator, mut before) = (vec![1_u8], vec![1_u8]);
    let (mut length, mut shift, mut last) = (0, 1, 1_u8);
    for at in 0..syndromes.len() {
        let terms = locator.iter().zip(syndromes[..=at].iter().rev());
        let discrepancy = terms.fold(0, |sum, (term, syndrome)| sum ^ times(*term, *syndrome));
        if discrepancy == 0 {
            shift += 1;
            continue;
        }
        let kept = locator.clone();
        let factor = over(discrepancy, last);
        locator.resize(locator.len().max(before.len() + shift), 0);
        for (term, earlier) in locator[shift..].iter_mut().zip(&before) {
            *term ^= times(factor, *earlier);
        }
        if length * 2 <= at {
            length = at + 1 - length;
            (before, last, shift) = (kept, discrepancy, 1);
        } else {
            shift += 1;
        }
    }
    while locator.last() == Some(&0) {
        locator.pop();
    }
    locator
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Chance;

    #[test]
    fn half_as_many_bytes_are_repaired_as_there_are_of_parity() {
        let mut chance = Chance::new(7);
        for parity in [7, 10, 17, 30] {
            for _ in 0..200 {
                let length = 5 + chance.below(110);
                let mut bytes: Vec<u8> = (0..length).map(|_| chance.below(256) as u8).collect();
                bytes.extend(parity_of(&bytes, parity));
                let right = bytes.clone();
                assert_eq!(repair(&mut bytes, parity), Some(()));
                for _ in 0..chance.below(parity / 2 + 1) {
                    bytes[chance.below(right.len())] = chance.below(256) as u8;
                }
                assert_eq!(repair(&mut bytes, parity), Some(()));
                assert_eq!(bytes, right);
            }
        }
    }

    #[test]
    fn bytes_by_chance_are_not_repaired() {
        let mut chance = Chance::new(3);
        let mut taken = 0;
        for _ in 0..500 {
            let mut bytes: Vec<u8> = (0..40).map(|_| chance.below(256) as u8).collect();
            taken += u32::from(repair(&mut bytes, 20).is_some());
        }
        assert_eq!(taken, 0);
    }
}
