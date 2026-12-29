//! The profile in an app that did not come from the App Store, which is XML within a signature.

// Whether the APNs for development knows an app with this profile.
pub(crate) fn is_for_development(profile: &[u8]) -> bool {
    let profile = String::from_utf8_lossy(profile);
    let after = profile.split_once("<key>aps-environment</key>");
    let value = after.and_then(|(_, after)| after.split_once("</string>"));
    value.is_some_and(|(value, _)| value.trim_end().ends_with("<string>development"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_tells_which_apns_knows_the_app() {
        let profile = |value: &str| {
            let xml = format!(
                "\u{1}\u{2}<key>get-task-allow</key><string>development</string>\n\
                 <key>aps-environment</key>\n\t<string>{value}</string>\u{0}"
            );
            is_for_development(xml.as_bytes())
        };
        assert!(profile("development"));
        assert!(!profile("production"));
        assert!(!is_for_development(b"<key>get-task-allow</key><true/>"));
    }
}
