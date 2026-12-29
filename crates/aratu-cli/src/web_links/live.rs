//! Whether a site has the files, as a phone would find them.

use std::process::Command;

use anyhow::{Result, bail};
use serde_json::Value;

use super::{FOLDER, FOR_ANDROID, FOR_APPLE, Files};
use crate::command::run;
use crate::output::{status, warn};

const SECONDS: &str = "15";
const JSON: &str = "application/json";

pub(super) fn is_right(site: &str, files: &Files) -> bool {
    let expected = [
        (FOR_ANDROID, &files.for_android, true),
        (FOR_APPLE, &files.for_apple, false),
    ];
    let is_right = |(name, expected, is_type_asked_for): (&str, &Value, bool)| {
        let address = format!("https://{site}/{FOLDER}/{name}");
        let judged = fetch(&address).and_then(|answer| judge(&answer, expected, is_type_asked_for));
        match &judged {
            Ok(()) => status("Found", address),
            Err(wrong) => warn("Wrong", format!("{address} {wrong}")),
        }
        judged.is_ok()
    };
    expected.map(is_right).iter().all(|is_right| *is_right)
}

#[derive(Debug, Default)]
struct Answer {
    code: String,
    kind: String,
    body: String,
}

fn fetch(address: &str) -> Result<Answer> {
    let mut ask = Command::new("curl");
    ask.args(["--silent", "--max-time", SECONDS]);
    ask.args(["--write-out", "\n%{http_code} %{content_type}", address]);
    let Ok(told) = run(&mut ask) else {
        bail!("does not answer");
    };
    let (body, last) = told.trim_end().rsplit_once('\n').unwrap_or(("", &told));
    let (code, kind) = last.split_once(' ').unwrap_or((last, ""));
    Ok(Answer {
        code: code.into(),
        kind: kind.into(),
        body: body.into(),
    })
}

fn judge(answer: &Answer, expected: &Value, is_type_asked_for: bool) -> Result<()> {
    match answer.code.as_str() {
        "200" => {}
        code if code.starts_with('3') => bail!("leads elsewhere, and the phones do not follow"),
        code => bail!("is not there: the site answers {code}"),
    }
    if is_type_asked_for && !answer.kind.starts_with(JSON) {
        bail!("is sent as {:?}, and has to be `{JSON}`", answer.kind);
    }
    let Ok(found) = serde_json::from_str::<Value>(&answer.body) else {
        bail!("is no JSON");
    };
    if let Some(missing) = missing_in(&found, expected) {
        bail!("does not have {missing}");
    }
    Ok(())
}

// A site may name other apps too, and more keys.
fn missing_in(found: &Value, expected: &Value) -> Option<String> {
    match (found, expected) {
        (Value::Array(found), Value::Array(expected)) => {
            let is_there = |one: &Value| found.iter().any(|other| missing_in(other, one).is_none());
            let missing = expected.iter().find(|one| !is_there(one))?;
            let nearest = found.iter().find_map(|other| missing_in(other, missing));
            nearest.or_else(|| Some(missing.to_string()))
        }
        (Value::Object(found), Value::Object(expected)) => {
            expected
                .iter()
                .find_map(|(key, expected)| match found.get(key) {
                    Some(found) => missing_in(found, expected),
                    None => Some(format!("{key:?}")),
                })
        }
        _ => (found != expected).then(|| expected.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn told(code: &str, kind: &str, body: &Value) -> String {
        let expected = json!([{ "target": { "name": "boats", "keys": ["AA"] } }]);
        let answer = Answer {
            code: code.into(),
            kind: kind.into(),
            body: body.to_string(),
        };
        judge(&answer, &expected, true).map_or_else(|wrong| wrong.to_string(), |()| "right".into())
    }

    #[test]
    fn a_file_with_the_app_among_others_is_right() {
        let others = json!([
            { "target": { "name": "nets", "keys": ["CC"] } },
            { "target": { "name": "boats", "keys": ["BB", "AA"] } },
        ]);
        assert_eq!(
            told("200", "application/json; charset=utf-8", &others),
            "right"
        );
    }

    #[test]
    fn what_a_phone_would_not_take_is_told() {
        let ours = json!([{ "target": { "name": "boats", "keys": ["BB"] } }]);
        assert!(told("301", JSON, &ours).starts_with("leads elsewhere"));
        assert!(told("404", JSON, &ours).contains("answers 404"));
        assert!(told("200", "text/plain", &ours).contains("\"text/plain\""));
        assert_eq!(told("200", JSON, &ours), "does not have \"AA\"");
        assert_eq!(
            told("200", JSON, &json!([])),
            format!(
                "does not have {}",
                json!({"target": {"name": "boats", "keys": ["AA"]}})
            )
        );
    }
}
