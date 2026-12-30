//! The code of a country before a phone number, by the list of ITU-T E.164.

// 1 and 7 are a code alone, some have two digits, and the others three.
pub(super) fn without_country_code(text: &str) -> Option<&str> {
    let number = text.trim_start().strip_prefix('+')?;
    let digits = number
        .char_indices()
        .filter_map(|(at, sign)| Some((at, sign.to_digit(10)?)));
    let (_, first) = digits.clone().next()?;
    let (_, second) = digits.clone().nth(1)?;
    let length = match 10 * first + second {
        10..=19 | 70..=79 => 1,
        20 | 27 | 30..=34 | 36 | 39..=41 | 43..=49 | 51..=58 => 2,
        60..=66 | 81 | 82 | 84 | 86 | 90..=95 | 98 => 2,
        _ => 3,
    };
    let (last, _) = digits.clone().nth(length - 1)?;
    Some(&number[last + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_goes_on_after_the_code_of_its_country() {
        let numbers = [
            ("+55 11 98765-4321", Some(" 11 98765-4321")),
            ("+551133334444", Some("1133334444")),
            (" +1 (415) 555-0100", Some(" (415) 555-0100")),
            ("+7 912 345-67-89", Some(" 912 345-67-89")),
            ("+351 912 345 678", Some(" 912 345 678")),
            ("+3", None),
            ("11 98765-4321", None),
        ];
        for (number, rest) in numbers {
            assert_eq!(without_country_code(number), rest, "{number}");
        }
    }
}
