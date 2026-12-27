//! The form of what is counted for a whole number, by the plural rules of the Unicode CLDR. Each rule
//! is named after one of its languages, and `aratu-macros` knows which languages have it.

const ZERO: usize = 0;
const ONE: usize = 1;
const TWO: usize = 2;
const FEW: usize = 3;
const MANY: usize = 4;
pub(super) const OTHER: usize = 5;

const MILLION: u64 = 1_000_000;

fn is_million(count: u64) -> bool {
    count != 0 && count.is_multiple_of(MILLION)
}

pub fn japanese(_: u64) -> usize {
    OTHER
}

pub fn english(count: u64) -> usize {
    if count == 1 { ONE } else { OTHER }
}

pub fn spanish(count: u64) -> usize {
    if is_million(count) {
        MANY
    } else {
        english(count)
    }
}

pub fn hindi(count: u64) -> usize {
    if count <= 1 { ONE } else { OTHER }
}

pub fn french(count: u64) -> usize {
    if is_million(count) {
        MANY
    } else {
        hindi(count)
    }
}

pub fn russian(count: u64) -> usize {
    match (count % 10, count % 100) {
        (1, end) if end != 11 => ONE,
        (2..=4, end) if !(12..=14).contains(&end) => FEW,
        _ => MANY,
    }
}

pub fn polish(count: u64) -> usize {
    match russian(count) {
        _ if count == 1 => ONE,
        FEW => FEW,
        _ => MANY,
    }
}

pub fn czech(count: u64) -> usize {
    match count {
        1 => ONE,
        2..=4 => FEW,
        _ => OTHER,
    }
}

pub fn serbian(count: u64) -> usize {
    match russian(count) {
        MANY => OTHER,
        form => form,
    }
}

pub fn arabic(count: u64) -> usize {
    match (count, count % 100) {
        (0, _) => ZERO,
        (1, _) => ONE,
        (2, _) => TWO,
        (_, 3..=10) => FEW,
        (_, 11..=99) => MANY,
        _ => OTHER,
    }
}

pub fn hebrew(count: u64) -> usize {
    match count {
        1 => ONE,
        2 => TWO,
        _ => OTHER,
    }
}

pub fn icelandic(count: u64) -> usize {
    match russian(count) {
        ONE => ONE,
        _ => OTHER,
    }
}

pub fn lithuanian(count: u64) -> usize {
    match (count % 10, count % 100) {
        (_, 11..=19) | (0, _) => OTHER,
        (1, _) => ONE,
        _ => FEW,
    }
}

pub fn latvian(count: u64) -> usize {
    match (count % 10, count % 100) {
        (_, 11..=19) | (0, _) => ZERO,
        (1, _) => ONE,
        _ => OTHER,
    }
}

pub fn romanian(count: u64) -> usize {
    match (count, count % 100) {
        (1, _) => ONE,
        (0, _) | (_, 1..=19) => FEW,
        _ => OTHER,
    }
}

pub fn slovenian(count: u64) -> usize {
    match count % 100 {
        1 => ONE,
        2 => TWO,
        3 | 4 => FEW,
        _ => OTHER,
    }
}

pub fn filipino(count: u64) -> usize {
    match count % 10 {
        4 | 6 | 9 => OTHER,
        _ => ONE,
    }
}

pub fn colognian(count: u64) -> usize {
    match count {
        0 => ZERO,
        1 => ONE,
        _ => OTHER,
    }
}

pub fn tachelhit(count: u64) -> usize {
    match count {
        0 | 1 => ONE,
        2..=10 => FEW,
        _ => OTHER,
    }
}

pub fn tamazight(count: u64) -> usize {
    match count {
        0 | 1 | 11..=99 => ONE,
        _ => OTHER,
    }
}

pub fn scottish_gaelic(count: u64) -> usize {
    match count {
        1 | 11 => ONE,
        2 | 12 => TWO,
        3..=19 => FEW,
        _ => OTHER,
    }
}

pub fn irish(count: u64) -> usize {
    match count {
        1 => ONE,
        2 => TWO,
        3..=6 => FEW,
        7..=10 => MANY,
        _ => OTHER,
    }
}

pub fn breton(count: u64) -> usize {
    let end = count % 100;
    match count % 10 {
        1 if !matches!(end, 11 | 71 | 91) => ONE,
        2 if !matches!(end, 12 | 72 | 92) => TWO,
        3 | 4 | 9 if !matches!(end, 10..=19 | 70..=79 | 90..=99) => FEW,
        _ if is_million(count) => MANY,
        _ => OTHER,
    }
}

pub fn manx(count: u64) -> usize {
    match (count % 10, count % 100) {
        (1, _) => ONE,
        (2, _) => TWO,
        (_, 0 | 20 | 40 | 60 | 80) => FEW,
        _ => OTHER,
    }
}

pub fn cornish(count: u64) -> usize {
    let thousands = count % 100_000;
    let is_round = count.is_multiple_of(1_000)
        && matches!(thousands, 1_000..=20_000 | 40_000 | 60_000 | 80_000);
    match (count, count % 100) {
        (0, _) => ZERO,
        (1, _) => ONE,
        (_, 2 | 22 | 42 | 62 | 82) => TWO,
        _ if is_round || count % MILLION == 100_000 => TWO,
        (_, 3 | 23 | 43 | 63 | 83) => FEW,
        (_, 1 | 21 | 41 | 61 | 81) => MANY,
        _ => OTHER,
    }
}

pub fn maltese(count: u64) -> usize {
    match (count, count % 100) {
        (1, _) => ONE,
        (2, _) => TWO,
        (0, _) | (_, 3..=10) => FEW,
        (_, 11..=19) => MANY,
        _ => OTHER,
    }
}

pub fn welsh(count: u64) -> usize {
    match count {
        0 => ZERO,
        1 => ONE,
        2 => TWO,
        3 => FEW,
        6 => MANY,
        _ => OTHER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // As the ICU of macOS 26 says, a digit for the form of each number.
    const NUMBERS: [u64; 6] = [100, 101, 102, 103, 111, MILLION];

    #[test]
    fn each_number_has_the_form_that_its_language_gives_it() {
        type Rule = fn(u64) -> usize;
        let rules: [(Rule, &str); 27] = [
            (japanese, "5555555555555555555555555555555555555"),
            (english, "5155555555555555555555555555555555555"),
            (spanish, "5155555555555555555555555555555555554"),
            (hindi, "1155555555555555555555555555555555555"),
            (french, "1155555555555555555555555555555555554"),
            (russian, "4133344444444444444441333444444413344"),
            (polish, "4133344444444444444444333444444443344"),
            (czech, "5133355555555555555555555555555555555"),
            (serbian, "5133355555555555555551333555555513355"),
            (arabic, "0123333333344444444444444444444555345"),
            (hebrew, "5125555555555555555555555555555555555"),
            (icelandic, "5155555555555555555551555555555515555"),
            (lithuanian, "5133333333555555555551333333335513355"),
            (latvian, "0155555555000000000001555555550015500"),
            (romanian, "3133333333333333333355555555555533335"),
            (slovenian, "5123355555555555555555555555555512355"),
            (filipino, "1111515115111151511511115151151111111"),
            (colognian, "0155555555555555555555555555555555555"),
            (tachelhit, "1133333333355555555555555555555555555"),
            (tamazight, "1155555555511111111111111111111555555"),
            (scottish_gaelic, "5123333333312333333355555555555555555"),
            (irish, "5123333444455555555555555555555555555"),
            (breton, "5123355553555555555551233555535512354"),
            (manx, "3125555555512555555531255555555312513"),
            (cornish, "0123555555555555555554235555555542355"),
            (maltese, "3123333333344444444455555555555555345"),
            (welsh, "0123554555555555555555555555555555555"),
        ];
        for (at, (rule, expected)) in rules.into_iter().enumerate() {
            let numbers = (0..=30).chain(NUMBERS);
            let forms: String = numbers.map(|count| rule(count).to_string()).collect();
            assert_eq!(forms, expected, "the rule at {at}");
        }
    }
}
