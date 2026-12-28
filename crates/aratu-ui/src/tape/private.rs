//! What nobody but the app and its server may read, on the way to a tape. It stays as long as it was, so that
//! the app that is played finds a text where there was one.

use std::borrow::Cow;

const HIDDEN: u8 = b'x';
const SECRET_NAMES: [&str; 8] = [
    "token",
    "secret",
    "passw",
    "api_key",
    "apikey",
    "api-key",
    "credential",
    "jwt",
];
const SECRET_HEADERS: [&str; 3] = ["authorization", "cookie", "auth"];

fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SECRET_NAMES.iter().any(|part| name.contains(part))
}

fn hidden(value: &str) -> String {
    char::from(HIDDEN).to_string().repeat(value.chars().count())
}

pub(super) fn header<'a>(name: &str, value: &'a str) -> Cow<'a, str> {
    let lower = name.to_ascii_lowercase();
    if is_secret(name) || SECRET_HEADERS.iter().any(|part| lower.contains(part)) {
        hidden(value).into()
    } else {
        value.into()
    }
}

pub(crate) fn address(url: &str) -> String {
    let (place, values) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
    let mut told = place.to_owned();
    for pair in values.split_inclusive(['&', '#']) {
        match pair.split_once('=') {
            Some((name, value)) if is_secret(name) => {
                let end = value.trim_end_matches(['&', '#']).len();
                told.extend([name, "=private", &value[end..]]);
            }
            _ => told += pair,
        }
    }
    told
}

pub(super) fn answer(bytes: &[u8]) -> Cow<'_, [u8]> {
    let mut told = Cow::Borrowed(bytes);
    let mut at = 0;
    while let Some(value) = next_secret(bytes, &mut at) {
        told.to_mut()[value].fill(HIDDEN);
    }
    told
}

// The place of the next text whose name says that it is one, without its quotes.
fn next_secret(bytes: &[u8], at: &mut usize) -> Option<std::ops::Range<usize>> {
    while let Some(name) = next_text(bytes, at) {
        let after = |at: usize| {
            let blank = bytes[at..]
                .iter()
                .position(|byte| !byte.is_ascii_whitespace());
            blank.map(|blank| at + blank)
        };
        let Some(colon) = after(*at).filter(|colon| bytes[*colon] == b':') else {
            continue;
        };
        let Some(value) = after(colon + 1).filter(|value| bytes[*value] == b'"') else {
            continue;
        };
        *at = value;
        let value = next_text(bytes, at)?;
        if std::str::from_utf8(&bytes[name]).is_ok_and(is_secret) {
            return Some(value);
        }
    }
    None
}

// One that goes on in the next part of the answer ends here.
fn next_text(bytes: &[u8], at: &mut usize) -> Option<std::ops::Range<usize>> {
    let start = *at + bytes.get(*at..)?.iter().position(|byte| *byte == b'"')? + 1;
    let mut end = start;
    while end < bytes.len() && bytes[end] != b'"' {
        end += if bytes[end] == b'\\' { 2 } else { 1 };
    }
    let end = end.min(bytes.len());
    *at = (end + 1).min(bytes.len());
    Some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(answer_of_a_server: &str) -> String {
        String::from_utf8(answer(answer_of_a_server.as_bytes()).into_owned()).expect("a text")
    }

    #[test]
    fn what_lets_somebody_in_is_as_long_and_says_nothing() {
        assert_eq!(
            told(r#"{"access_token" : "eyJh\"bGc","name":"Ana","expires":9}"#),
            r#"{"access_token" : "xxxxxxxxx","name":"Ana","expires":9}"#
        );
        assert_eq!(
            told(r#"{"tokens":["a"],"Password":"b c"}"#),
            r#"{"tokens":["a"],"Password":"xxx"}"#
        );
        assert_eq!(told(r#"{"refreshToken":"abc"#), r#"{"refreshToken":"xxx"#);
        let plain = r#"[{"title":"token"},{"text":"a \"secret\": \"b\""}]"#;
        assert_eq!(told(plain), plain);
        assert!(matches!(answer(b"\x89PNG"), Cow::Borrowed(_)));
    }

    #[test]
    fn an_address_keeps_what_tells_where_it_goes() {
        assert_eq!(
            address("https://a.b/c?page=2&api_key=q7#d"),
            "https://a.b/c?page=2&api_key=private#d"
        );
        assert_eq!(address("https://a.b/token/7"), "https://a.b/token/7");
        assert_eq!(
            address("app://in#access_token=1&state=2"),
            "app://in#access_token=private&state=2"
        );
    }

    #[test]
    fn a_header_of_the_session_is_hidden() {
        assert_eq!(header("Set-Cookie", "id=7"), "xxxx");
        assert_eq!(header("Content-Type", "text/plain"), "text/plain");
    }

    #[test]
    fn a_damaged_answer_is_read_to_its_end() {
        aratu_damage::read_damaged(br#"{"token":"a\"b","b":[{"password":"\\"}]}"#, |copy| {
            assert_eq!(answer(copy).len(), copy.len());
        });
    }
}
