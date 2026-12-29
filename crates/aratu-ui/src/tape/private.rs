//! What nobody but the app and its server may read, on the way to a tape. It stays as long as it was, so that
//! the app that is played finds a text where there was one.

use std::borrow::Cow;

use aratu_net::Response;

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

pub(crate) fn hidden(value: &str) -> String {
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

fn with_private_values(url: &str, is_private: impl Fn(&str) -> bool) -> String {
    let (place, values) = url.split_at(url.find(['?', '#']).unwrap_or(url.len()));
    let mut told = place.to_owned();
    for pair in values.split_inclusive(['&', '#']) {
        match pair.split_once('=') {
            Some((name, value)) if is_private(name) => {
                let end = value.trim_end_matches(['&', '#']).len();
                told.extend([name, "=private", &value[end..]]);
            }
            _ => told += pair,
        }
    }
    told
}

pub(crate) fn address(url: &str) -> String {
    with_private_values(url, is_secret)
}

/// Returns an address with the names of its values and without the values, for one that lets somebody in.
#[doc(hidden)]
pub fn address_without_values(url: &str) -> String {
    with_private_values(url, |_| true)
}

/// Returns a text without what lets somebody in, by the names that it has in JSON or in an address.
#[doc(hidden)]
pub fn text_without_secrets(text: &str) -> String {
    message(text).into_owned()
}

pub(super) fn file(bytes: &[u8]) -> Cow<'_, [u8]> {
    match bytes.trim_ascii_start().first() {
        Some(b'{' | b'[') => answer(bytes),
        _ => Cow::Borrowed(bytes),
    }
}

/// Returns what a session may have of the answer of a server.
#[doc(hidden)]
pub fn without_secrets(response: &Response) -> Response {
    let headers = response.headers.iter();
    let headers = headers.map(|(name, value)| (name.clone(), header(name, value).into_owned()));
    Response {
        status: response.status,
        url: address(&response.url),
        headers: headers.collect(),
        body: answer(&response.body).into_owned(),
    }
}

pub(super) fn answer(bytes: &[u8]) -> Cow<'_, [u8]> {
    let mut told = Cow::Borrowed(bytes);
    for next in [next_secret, next_secret_of_an_address] {
        let mut at = 0;
        while let Some(value) = next(bytes, &mut at) {
            told.to_mut()[value].fill(HIDDEN);
        }
    }
    told
}

pub(super) fn message(text: &str) -> Cow<'_, str> {
    match answer(text.as_bytes()) {
        Cow::Borrowed(_) => text.into(),
        Cow::Owned(told) => String::from_utf8_lossy(&told).into_owned().into(),
    }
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

fn next_secret_of_an_address(bytes: &[u8], at: &mut usize) -> Option<std::ops::Range<usize>> {
    let is_of_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || b"-_.%[]".contains(byte);
    let is_of_a_value = |byte: &u8| byte.is_ascii_graphic() && !b"&#;\"'<>\\".contains(byte);
    let length = |bytes: &[u8], is_of_it: fn(&u8) -> bool| {
        let end = bytes.iter().position(|byte| !is_of_it(byte));
        end.unwrap_or(bytes.len())
    };
    while let Some(start) = bytes
        .get(*at..)?
        .iter()
        .position(|byte| b"?&#;".contains(byte))
    {
        let name = *at + start + 1;
        *at = name + length(&bytes[name..], is_of_a_name);
        if bytes.get(*at) != Some(&b'=') {
            continue;
        }
        let (name, value) = (&bytes[name..*at], *at + 1);
        let end = value + length(&bytes[value..], is_of_a_value);
        if std::str::from_utf8(name).is_ok_and(is_secret) && end > value {
            *at = end;
            return Some(value..end);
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
    fn an_address_within_an_answer_lets_nobody_in_either() {
        assert_eq!(
            told(r#"{"film":"https://a.b/c?token=7f3a&page=2#x","size":9}"#),
            r#"{"film":"https://a.b/c?token=xxxx&page=2#x","size":9}"#
        );
        assert_eq!(
            told("<a href='/in?a=1&amp;api_key=q7'>In</a>"),
            "<a href='/in?a=1&amp;api_key=xx'>In</a>"
        );
        let plain = "Is it a token? No=yes & token = 7; tokens?";
        assert_eq!(told(plain), plain);
        assert_eq!(message(r#"{"jwt":"é7"}"#), r#"{"jwt":"xxx"}"#);
    }

    #[test]
    fn a_file_of_the_app_is_as_an_answer_if_it_is_json() {
        let session = br#" {"user":"Ana","token":"abc"}"#;
        assert_eq!(*file(session), *br#" {"user":"Ana","token":"xxx"}"#);
        let picture = b"GIF89a \"token\":\"abc\"";
        assert!(matches!(file(picture), Cow::Borrowed(_)));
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
    fn an_address_that_lets_somebody_in_has_only_its_names() {
        for (address, told) in [
            (
                "app://done?code=4/0Ab&state=x#id=7",
                "app://done?code=private&state=private#id=private",
            ),
            ("app://done#token=abc", "app://done#token=private"),
            ("app://left?denied", "app://left?denied"),
            ("https://a.b/c", "https://a.b/c"),
        ] {
            assert_eq!(address_without_values(address), told);
        }
    }

    #[test]
    fn a_header_of_the_session_is_hidden() {
        assert_eq!(header("Set-Cookie", "id=7"), "xxxx");
        assert_eq!(header("Content-Type", "text/plain"), "text/plain");
    }

    #[test]
    fn a_damaged_answer_is_read_to_its_end() {
        let answer_of_a_server = br#"{"token":"a\"b","b":[{"password":"\\"}],"c":"/d?jwt=e&f=g"}"#;
        aratu_damage::read_damaged(answer_of_a_server, |copy| {
            assert_eq!(answer(copy).len(), copy.len());
        });
    }
}
