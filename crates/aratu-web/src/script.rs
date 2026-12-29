//! JavaScript that an app runs in a page, and what it returns.

use aratu_ui::{Written, text_without_secrets};
use serde::{Deserialize, Serialize};

/// Why a script returned no result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    #[error("the page is not on the screen")]
    NotShown,
    #[error("the script failed: {0}")]
    Script(String),
}

pub(crate) const WRITTEN: Written<Result<String, Error>> = Written {
    write: |result| {
        let result = result.as_ref().map(|json| text_without_secrets(json));
        serde_json::to_vec(&result).unwrap_or_default()
    },
    read: |json| serde_json::from_slice(json).ok(),
};

// Android does not report the errors of a script, so the script returns its own: this prefix and
// the code points of the message, which need no escaping.
const ERROR_PREFIX: &str = "{\"aratu: the script failed\":[";

#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android")),
    expect(dead_code, reason = "this platform has no web view")
)]
pub(crate) fn wrap_script(script: &str) -> String {
    let code_points = "Array.from(String(error), letter => letter.codePointAt(0))";
    format!("try {{\n{script}\n}} catch (error) {{ ({ERROR_PREFIX}...{code_points}]}}) }}")
}

#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android", test)),
    expect(dead_code, reason = "this platform has no web view")
)]
pub(crate) fn parse_result(json: String) -> Result<String, Error> {
    let error = json.strip_prefix(ERROR_PREFIX);
    let Some(code_points) = error.and_then(|rest| rest.strip_suffix("]}")) else {
        return Ok(json);
    };
    let message = code_points
        .split(',')
        .filter_map(|code_point| char::from_u32(code_point.parse().ok()?))
        .collect();
    Err(Error::Script(message))
}

// Rust shows a text with its quotes and escapes, and they are those of JavaScript.
#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android", test)),
    expect(dead_code, reason = "this platform has no web view")
)]
pub(crate) fn script_to(address: &str) -> String {
    format!("location.href = {address:?}")
}

pub(crate) fn problem_of_name(name: &str) -> Option<&'static str> {
    let is_letter = |letter: char| letter.is_ascii_alphabetic() || letter == '_';
    let is_name = name.starts_with(is_letter)
        && name
            .chars()
            .all(|letter| is_letter(letter) || letter.is_ascii_digit());
    (!is_name).then_some("it is a word of letters, digits and `_`, as a variable of JavaScript")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_result_of_a_script_is_not_changed() {
        for json in [
            "null",
            "[1,2]",
            "{\"a\":[1]}",
            "\"{\\\"aratu: the script failed\"",
        ] {
            assert_eq!(parse_result(json.into()), Ok(json.into()));
        }
    }

    #[test]
    fn an_error_message_can_have_any_character() {
        let message = "Error: \"so\"\n\\ caranguejo é 🦀";
        let code_points: Vec<_> = message
            .chars()
            .map(|character| u32::from(character).to_string())
            .collect();
        let json = format!("{ERROR_PREFIX}{}]}}", code_points.join(","));
        assert_eq!(parse_result(json), Err(Error::Script(message.into())));
    }

    #[test]
    fn a_session_has_a_result_without_its_secrets() {
        let on_a_tape = |result| (WRITTEN.read)(&(WRITTEN.write)(&result));
        assert_eq!(
            on_a_tape(Ok(r#"{"token":"abc","boat":7}"#.into())),
            Some(Ok(r#"{"token":"xxx","boat":7}"#.into()))
        );
        let failed = Err(Error::Script("no such boat".into()));
        assert_eq!(on_a_tape(failed.clone()), Some(failed));
    }

    #[test]
    fn an_address_cannot_end_the_script_that_it_is_in() {
        let script = script_to("https://tides.example/#\"+alert(7)+\"\\\n\u{2028}é");
        assert_eq!(
            script,
            r#"location.href = "https://tides.example/#\"+alert(7)+\"\\\n\u{2028}é""#
        );
    }

    #[test]
    fn a_name_in_a_page_is_one_of_javascript() {
        for name in ["app", "_app2", "ReactNativeWebView"] {
            assert_eq!(problem_of_name(name), None, "{name}");
        }
        for name in ["", "2app", "my-app", "app.say", "a b", "crab🦀"] {
            assert!(problem_of_name(name).is_some(), "{name}");
        }
    }
}
