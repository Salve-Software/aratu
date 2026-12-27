//! How the server of an app fares while the app is explored, and its disk.

use std::time::Duration;

use aratu_ui::{Headless, net, set_slow_disk};
use serde_json::Value;

const SECONDS_TO_ANSWER: u64 = 4;
const SECONDS_TO_LOOK: f64 = 1.0;
const FAILURE: u16 = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Conditions {
    #[default]
    Good,
    SlowServer,
    NoServer,
    LateFailure,
    ServerError,
    EmptyAnswer(String),
    SlowDisk,
}

fn emptied(value: Value) -> Value {
    match value {
        Value::Array(_) => Value::Array(Vec::new()),
        Value::Object(fields) => {
            let fields = fields
                .into_iter()
                .map(|(name, value)| (name, emptied(value)));
            Value::Object(fields.collect())
        }
        other => other,
    }
}

impl Conditions {
    pub(crate) fn empty_as(body: &[u8]) -> Option<Self> {
        let full: Value = serde_json::from_slice(body).ok()?;
        let empty = emptied(full.clone());
        (empty != full).then(|| Self::EmptyAnswer(empty.to_string()))
    }

    pub(crate) fn is_late(&self) -> bool {
        matches!(self, Self::SlowServer | Self::LateFailure)
    }

    pub(crate) fn begin(&self) {
        let delay = if self.is_late() { SECONDS_TO_ANSWER } else { 0 };
        net::delay_answers(Duration::from_secs(delay));
        set_slow_disk(*self == Self::SlowDisk);
    }

    // Once it is open, for the requests that it began with have not arrived yet.
    pub(crate) fn go_on(&self) {
        match self {
            Self::Good | Self::SlowServer | Self::SlowDisk => {}
            Self::NoServer | Self::LateFailure => {
                net::respond_with(|_| Err(net::Error::Unreachable));
            }
            Self::ServerError => net::respond_with(|_| {
                Ok(net::Response {
                    status: FAILURE,
                    ..net::Response::default()
                })
            }),
            Self::EmptyAnswer(body) => {
                let body = body.clone().into_bytes();
                net::respond_with(move |_| {
                    Ok(net::Response {
                        status: 200,
                        body: body.clone(),
                        ..net::Response::default()
                    })
                });
            }
        }
    }

    pub(crate) fn rest(&self, app: &mut Headless) {
        if self.is_late() {
            app.advance(SECONDS_TO_LOOK);
        } else {
            app.settle();
        }
    }

    pub(crate) fn code_of_rest(&self) -> String {
        if self.is_late() {
            format!("app.advance({SECONDS_TO_LOOK:?});")
        } else {
            "app.settle();".into()
        }
    }

    pub(crate) fn code_to_begin(&self) -> Option<String> {
        match self {
            Self::SlowServer | Self::LateFailure => Some(format!(
                "aratu::net::delay_answers(std::time::Duration::from_secs({SECONDS_TO_ANSWER}));"
            )),
            Self::SlowDisk => Some("aratu::database::delay_first_rows();".into()),
            _ => None,
        }
    }

    pub(crate) fn code_to_go_on(&self) -> Option<String> {
        let response = |status: u16, body: &str| {
            format!(
                "Ok(aratu::net::Response {{\n    status: {status},\n    body: {body:?}.into(),\n    \
                 ..aratu::net::Response::default()\n}})"
            )
        };
        let answer = match self {
            Self::Good | Self::SlowServer | Self::SlowDisk => return None,
            Self::NoServer | Self::LateFailure => "Err(aratu::net::Error::Unreachable)".into(),
            Self::ServerError => response(FAILURE, ""),
            Self::EmptyAnswer(body) => response(200, body),
        };
        Some(format!("aratu::net::respond_with(|_| {answer});"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_emptied_of_what_is_in_its_lists() {
        let empty = |body: &str| Conditions::empty_as(body.as_bytes());
        let expected = Conditions::EmptyAnswer(r#"{"at":7,"harbors":[]}"#.into());
        assert_eq!(
            empty(r#"{"harbors":[{"name":"Santos"}],"at":7}"#),
            Some(expected)
        );
        assert_eq!(empty("[1, 2]"), Some(Conditions::EmptyAnswer("[]".into())));
        assert_eq!(empty("[]"), None, "it is empty already");
        assert_eq!(empty("<html>"), None);
    }
}
