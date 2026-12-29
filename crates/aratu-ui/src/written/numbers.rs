//! Numbers, percentages and money, by the signs that a language puts between and around the digits.

use std::rc::Rc;

use super::pattern::digit_from;
use super::{Writer, english, with};
use crate::language::user;
use crate::tape::fact;

// Every digit is in it once, and enough of them to see each group.
const SAMPLE: f64 = 12_345_678.9;
const SAMPLE_DIGITS: usize = 8;
const SHORT_SAMPLE: f64 = 1_234.0;
const SHORT_SAMPLE_DIGITS: usize = 4;
const MOST_DECIMALS: u8 = 9;
const WITH_OWN_DIGITS: [&str; 20] = [
    "ar", "as", "bho", "bn", "ckb", "dz", "fa", "ff", "ks", "lrc", "mni", "mr", "my", "mzn", "ne",
    "pa", "ps", "sat", "sd", "ur",
];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NumberStyle {
    pub(super) zero: char,
    pub(super) decimal: String,
    pub(super) group: String,
    pub(super) group_sizes: [usize; 2],
    pub(super) least_grouped: usize,
    pub(super) around: [[String; 2]; 2],
    pub(super) decimals: usize,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount {
    Whole(i128),
    Real(f64),
}

macro_rules! amounts {
    ($amount:ident: $($kind:ty),*) => {
        $(impl From<$kind> for Amount {
            fn from(value: $kind) -> Self {
                Self::$amount(value.into())
            }
        })*
    };
}

amounts!(Whole: i8, i16, i32, i64, i128, u8, u16, u32, u64);
amounts!(Real: f32, f64);

impl From<usize> for Amount {
    fn from(value: usize) -> Self {
        Self::Whole(value as i128)
    }
}

impl From<isize> for Amount {
    fn from(value: isize) -> Self {
        Self::Whole(value as i128)
    }
}

/// Writes a number with so many decimals as the user does: "1,234.5", "1.234,5" or "١٬٢٣٤٫٥".
pub fn number(value: impl Into<Amount>, decimals: u8) -> String {
    let style = with(|writer| writer.number_style(""));
    style.write(value.into(), decimals.min(MOST_DECIMALS).into())
}

/// Writes a part of one as a percentage, with no decimals: 0.25 is "25%" or "25 %".
pub fn percent(part: impl Into<Amount>) -> String {
    let style = with(|writer| writer.number_style("%"));
    let part = match part.into() {
        Amount::Whole(whole) => whole as f64,
        Amount::Real(real) => real,
    };
    style.write(Amount::Real(part * 100.0), 0)
}

/// Writes an amount of money by the three letters of its currency, with as many decimals as that has:
/// "€9.90" or "9,90 €", and "¥1,200". It changes nothing into another currency.
#[cfg_attr(debug_assertions, track_caller)]
pub fn money(amount: impl Into<Amount>, currency: &str) -> String {
    let is_code = currency.len() == 3 && currency.bytes().all(|byte| byte.is_ascii_uppercase());
    debug_assert!(
        is_code,
        "{currency:?} is no currency: its three letters are, as `EUR`, `USD` or `BRL`"
    );
    let style = with(|writer| writer.number_style(if is_code { currency } else { "" }));
    style.write(amount.into(), style.decimals)
}

pub(super) fn zero() -> char {
    let may_be_another = user::with_locale(|locale| {
        let language = locale.tag.split('-').next().unwrap_or_default();
        WITH_OWN_DIGITS.contains(&language)
    });
    if may_be_another {
        with(|writer| writer.number_style("").zero)
    } else {
        '0'
    }
}

impl Writer {
    fn number_style(&mut self, unit: &str) -> Rc<NumberStyle> {
        if let Some(style) = self.numbers.get(unit) {
            return Rc::clone(style);
        }
        let system = |tag: Option<&str>| {
            let decimals = matches!(unit, "" | "%").then_some(1);
            let written = |value: f64| {
                fact(
                    || format!("number {value}, {decimals:?}, {unit}, {tag:?}"),
                    || aratu_shell::written::number(value, decimals, unit, tag),
                )
            };
            let sample = if unit == "%" { SAMPLE / 100.0 } else { SAMPLE };
            let short = if unit == "%" {
                SHORT_SAMPLE / 100.0
            } else {
                SHORT_SAMPLE
            };
            NumberStyle::of_samples([&written(sample)?, &written(-sample)?, &written(short)?])
        };
        let style = Rc::new(self.ask(system, || english::number_style(unit)));
        self.numbers.insert(unit.to_owned(), Rc::clone(&style));
        style
    }
}

struct Sample {
    zero: char,
    around: [String; 2],
    between: Vec<(usize, String)>,
    digits: usize,
}

impl Sample {
    // The first digit of each sample is a one.
    fn read(text: &str) -> Option<Self> {
        let (start, one) = text
            .char_indices()
            .find(|(_, letter)| letter.is_numeric())?;
        let zero = char::from_u32(u32::from(one) - 1)?;
        let is_digit = |letter: char| {
            (0..10).contains(&(i64::from(u32::from(letter)) - i64::from(u32::from(zero))))
        };
        let last = text.rfind(is_digit)?;
        let end = last + text[last..].chars().next()?.len_utf8();
        let mut between: Vec<(usize, String)> = Vec::new();
        let mut digits = 0;
        for letter in text[start..end].chars() {
            if is_digit(letter) {
                digits += 1;
            } else if let Some((_, sign)) = between.last_mut().filter(|(at, _)| *at == digits) {
                sign.push(letter);
            } else {
                between.push((digits, letter.to_string()));
            }
        }
        let around = [&text[..start], &text[end..]].map(String::from);
        Some(Self {
            zero,
            around,
            between,
            digits,
        })
    }

    fn groups(&self, whole: usize) -> Vec<usize> {
        let ends = self.between.iter().map(|(at, _)| *at);
        ends.filter(|at| *at < whole).collect()
    }

    fn sign_at(&self, place: usize) -> Option<String> {
        let sign = self.between.iter().find(|(at, _)| *at == place);
        sign.map(|(_, sign)| sign.clone())
    }
}

impl NumberStyle {
    fn of_samples([positive, negative, short]: [&str; 3]) -> Option<Self> {
        let [positive, negative, short] = [positive, negative, short].map(Sample::read);
        let (positive, negative, short) = (positive?, negative?, short?);
        let whole = SAMPLE_DIGITS;
        let (group, group_sizes) = match positive.groups(whole)[..] {
            [] => (None, [0, 0]),
            [only] => (positive.sign_at(only), [whole - only; 2]),
            [.., before, last] => (positive.sign_at(last), [whole - last, last - before]),
        };
        let is_grouped_early = !short.groups(SHORT_SAMPLE_DIGITS).is_empty();
        Some(Self {
            zero: positive.zero,
            decimal: positive.sign_at(whole).unwrap_or_else(|| ".".into()),
            group: group.unwrap_or_default(),
            group_sizes,
            least_grouped: SHORT_SAMPLE_DIGITS + usize::from(!is_grouped_early),
            decimals: positive.digits.checked_sub(whole)?,
            around: [positive.around, negative.around],
        })
    }

    pub(super) fn write(&self, value: Amount, decimals: usize) -> String {
        let (written, is_negative) = match value {
            Amount::Whole(whole) => {
                let digits = whole.unsigned_abs().to_string();
                let sign = if decimals > 0 { "." } else { "" };
                (format!("{digits}{sign}{:0<decimals$}", ""), whole < 0)
            }
            Amount::Real(real) if real.is_finite() => {
                (format!("{:.decimals$}", real.abs()), real < 0.0)
            }
            Amount::Real(real) => return real.to_string(),
        };
        let is_negative = is_negative && written.contains(|digit| matches!(digit, '1'..='9'));
        let [before, after] = &self.around[usize::from(is_negative)];
        let (whole, part) = written.split_once('.').unwrap_or((&written, ""));
        let mut text = String::with_capacity(before.len() + written.len() * 2 + after.len());
        text.push_str(before);
        let has_groups = whole.len() >= self.least_grouped;
        for (at, digit) in whole.bytes().enumerate() {
            if has_groups && at > 0 && self.has_sign_before(whole.len() - at) {
                text.push_str(&self.group);
            }
            text.push(digit_from(self.zero, digit));
        }
        if !part.is_empty() {
            text.push_str(&self.decimal);
            text.extend(part.bytes().map(|digit| digit_from(self.zero, digit)));
        }
        text.push_str(after);
        text
    }

    fn has_sign_before(&self, digits_left: usize) -> bool {
        let [nearest, next] = self.group_sizes;
        nearest > 0 && digits_left >= nearest && (digits_left - nearest).is_multiple_of(next.max(1))
    }
}

pub(crate) fn write_count(count: i128, text: &mut String) {
    if count.unsigned_abs() < 1_000 {
        write_plainly(&count.to_string(), text);
    } else {
        text.push_str(&number(count, 0));
    }
}

/// Returns a number that Rust wrote in the digits and with the decimal sign of the user.
#[doc(hidden)]
pub fn localized(number: &str) -> String {
    let mut text = String::new();
    write_plainly(number, &mut text);
    text
}

pub(crate) fn write_plainly(number: &str, text: &mut String) {
    let zero = zero();
    let is_real = number.contains('.');
    if zero == '0' && !is_real {
        return text.push_str(number);
    }
    let style = with(|writer| writer.number_style(""));
    for letter in number.chars() {
        match letter {
            '.' => text.push_str(&style.decimal),
            '0'..='9' => text.push(digit_from(style.zero, letter as u8)),
            other => text.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(samples: [&str; 3], value: impl Into<Amount>, decimals: usize) -> String {
        let style = NumberStyle::of_samples(samples).expect("three samples");
        style.write(value.into(), decimals)
    }

    #[test]
    fn a_number_has_the_signs_of_its_language() {
        let german = ["12.345.678,9", "-12.345.678,9", "1.234"];
        assert_eq!(written(german, 1_234_567.891, 2), "1.234.567,89");
        assert_eq!(written(german, -1_234, 0), "-1.234");
        let hindi = ["1,23,45,678.9", "-1,23,45,678.9", "1,234"];
        assert_eq!(written(hindi, 1_234_567, 0), "12,34,567");
        assert_eq!(written(hindi, 1_234_567_890_u32, 0), "1,23,45,67,890");
        let spanish = ["12.345.678,9", "-12.345.678,9", "1234"];
        assert_eq!(written(spanish, 1_234, 0), "1234");
        assert_eq!(written(spanish, 12_345, 0), "12.345");
        let french = [
            "12\u{202f}345\u{202f}678,9",
            "-12\u{202f}345\u{202f}678,9",
            "1\u{202f}234",
        ];
        assert_eq!(written(french, 1_234.5, 1), "1\u{202f}234,5");
    }

    #[test]
    fn a_number_has_the_digits_of_its_language() {
        let arabic = ["١٢٬٣٤٥٬٦٧٨٫٩", "\u{61c}-١٢٬٣٤٥٬٦٧٨٫٩", "١٬٢٣٤"];
        assert_eq!(written(arabic, 9_050.25, 1), "٩٬٠٥٠٫٢");
        assert_eq!(written(arabic, -7, 0), "\u{61c}-٧");
        let burmese = ["၁၂,၃၄၅,၆၇၈.၉", "-၁၂,၃၄၅,၆၇၈.၉", "၁,၂၃၄"];
        assert_eq!(written(burmese, 1_000, 0), "၁,၀၀၀");
    }

    #[test]
    fn money_has_its_sign_where_the_language_puts_it() {
        let dutch = ["€ 12.345.678,90", "€ -12.345.678,90", "€ 1.234,00"];
        let style = NumberStyle::of_samples(dutch).expect("three samples");
        assert_eq!(style.decimals, 2);
        assert_eq!(style.write(Amount::Real(-9.9), style.decimals), "€ -9,90");
        let yen = ["¥12,345,679", "-¥12,345,679", "¥1,234"];
        assert_eq!(NumberStyle::of_samples(yen).expect("samples").decimals, 0);
        let dinar = [
            "‏12,345,678.900 د.ك.‏",
            "‏-12,345,678.900 د.ك.‏",
            "‏1,234.000 د.ك.‏",
        ];
        assert_eq!(NumberStyle::of_samples(dinar).expect("samples").decimals, 3);
        let turkish = ["%12.345.678,9", "-%12.345.678,9", "%1.234,0"];
        assert_eq!(written(turkish, 26, 0), "%26");
    }

    #[test]
    fn a_number_that_is_rounded_to_none_has_no_minus() {
        let english = ["12,345,678.9", "-12,345,678.9", "1,234"];
        assert_eq!(written(english, -0.04, 1), "0.0");
        assert_eq!(written(english, -0.06, 1), "-0.1");
        assert_eq!(written(english, 5, 2), "5.00");
        assert_eq!(written(english, f64::NAN, 1), "NaN");
        assert_eq!(written(english, i128::MIN, 0).len(), 52);
    }

    #[test]
    fn what_has_no_digits_is_no_sample() {
        for samples in [["", "", ""], ["NaN", "NaN", "NaN"]] {
            assert_eq!(NumberStyle::of_samples(samples), None);
        }
    }
}
