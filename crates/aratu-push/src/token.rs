//! Where a server sends what is for the app on this phone.

use serde::{Deserialize, Serialize};

/// Who brings what the server of an app sends to a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Service {
    /// APNs, for an app from the App Store or `TestFlight`.
    Apple,
    /// The APNs for development, `api.sandbox.push.apple.com`. The other one refuses its tokens.
    AppleSandbox,
    /// Firebase Cloud Messaging, whose name for a phone is an installation ID.
    Firebase,
}

/// The address of the app on this phone, for its server to send to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Token {
    pub service: Service,
    pub value: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_reads_who_brings_what_it_sends() {
        let token = Token {
            service: Service::AppleSandbox,
            value: "80f3".into(),
        };
        let json = serde_json::to_string(&token).expect("two texts");
        assert_eq!(json, r#"{"service":"apple-sandbox","value":"80f3"}"#);
        assert_eq!(
            serde_json::from_str::<Token>(&json).expect("the same"),
            token
        );
    }
}
