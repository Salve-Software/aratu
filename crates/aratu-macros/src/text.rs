//! A text with values in it, as `"{done} of {all}"`, turned into one where a byte stands for each.

use syn::{Error, LitStr};

// A value is the byte of its place, counted from 1. The next one up is a tab.
pub(crate) const MOST_VALUES: usize = 8;

pub(crate) struct Text {
    pub(crate) letters: String,
    pub(crate) unused_values: Vec<usize>,
}

impl Text {
    pub(crate) fn read(text: &LitStr, values: &[String]) -> syn::Result<Self> {
        let wrong = |told: String| Err(Error::new(text.span(), told));
        let written = text.value();
        if written.trim().is_empty() {
            return wrong("this text is empty".into());
        }
        let has_mark = |letter: char| (1..=MOST_VALUES).contains(&(letter as usize));
        if written.contains(has_mark) {
            return wrong("a text has no control characters, but `\\n` and `\\t`".into());
        }
        let mut letters = String::new();
        let mut unused_values: Vec<_> = (0..values.len()).collect();
        let mut rest = written.as_str();
        while let Some(at) = rest.find(['{', '}']) {
            letters.push_str(&rest[..at]);
            let brace = &rest[at..=at];
            let after = &rest[at + 1..];
            if let Some(after) = after.strip_prefix(brace) {
                letters.push_str(brace);
                rest = after;
                continue;
            }
            let end = after.find('}').filter(|_| brace == "{");
            let Some(end) = end else {
                return wrong(format!(
                    "a `{brace}` that is no value is written `{brace}{brace}`"
                ));
            };
            let name = &after[..end];
            let Some(place) = values.iter().position(|value| value == name) else {
                return wrong(no_such_value(name, values));
            };
            letters.push(char::from(place as u8 + 1));
            unused_values.retain(|other| *other != place);
            rest = &after[end + 1..];
        }
        letters.push_str(rest);
        Ok(Self {
            letters,
            unused_values,
        })
    }
}

fn no_such_value(name: &str, values: &[String]) -> String {
    let own = values.iter().map(|value| format!("`{{{value}}}`"));
    let own = own.collect::<Vec<_>>().join(", ");
    match name.split_once(':') {
        Some((value, _)) => format!(
            "a value is written as `{{{value}}}`, with nothing after its name: give the word \
             `number(price, 2)` or `money(price, \"EUR\")` for a number with decimals"
        ),
        None if values.is_empty() => format!(
            "this word has no values: `{{{name}}}` needs its name in parentheses, as in \
             `bought({name}) {{ … }}`"
        ),
        None => format!("`{{{name}}}` is none of the values of this word, which has {own}"),
    }
}

#[cfg(test)]
mod tests {
    use proc_macro2::Span;

    use super::*;

    fn read(text: &str, values: &[&str]) -> Result<(String, Vec<usize>), String> {
        let values: Vec<_> = values.iter().map(|value| (*value).to_owned()).collect();
        let text = Text::read(&LitStr::new(text, Span::call_site()), &values);
        text.map(|text| (text.letters, text.unused_values))
            .map_err(|error| error.to_string())
    }

    #[test]
    fn a_byte_stands_for_each_value() {
        let found = read("{done} of {all}, {done}!", &["done", "all"]);
        assert_eq!(found, Ok(("\u{1} of \u{2}, \u{1}!".into(), vec![])));
        assert_eq!(read("Sim, é 🦀", &[]), Ok(("Sim, é 🦀".into(), vec![])));
        assert_eq!(read("{{a}} }}", &[]), Ok(("{a} }".into(), vec![])));
    }

    #[test]
    fn a_value_that_is_left_out_is_told() {
        let found = read("{done}", &["done", "all"]).expect("a text");
        assert_eq!(found.1, [1]);
    }

    #[test]
    fn a_text_that_cannot_be_shown_as_it_is_says_why() {
        let told = |text, values| read(text, values).expect_err(text);
        assert_eq!(told(" ", &[]), "this text is empty");
        assert!(told("{al}", &["done", "all"]).ends_with("which has `{done}`, `{all}`"));
        assert!(told("{name}", &[]).contains("as in `bought(name)"));
        assert!(told("{price:.2}", &["price"]).contains("`number(price, 2)`"));
        assert!(told("a { b", &["b"]).ends_with("is written `{{`"));
        assert!(told("a } b", &["b"]).ends_with("is written `}}`"));
        assert!(told("a\u{1}", &[]).starts_with("a text has no control characters"));
    }
}
