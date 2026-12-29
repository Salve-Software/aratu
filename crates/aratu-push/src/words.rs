//! What the systems tell of a message, as Aratu says it.

use std::collections::BTreeMap;

use crate::Message;

const LINK: &str = "link";
const OF_FIREBASE: [&str; 2] = ["google.", "gcm."];

pub(crate) fn message(
    id: String,
    title: String,
    body: String,
    mut data: BTreeMap<String, String>,
) -> Message {
    data.retain(|name, _| !OF_FIREBASE.iter().any(|start| name.starts_with(start)));
    Message {
        id,
        title,
        body,
        link: data.remove(LINK),
        data,
    }
}

#[cfg(any(target_os = "ios", test))]
pub(crate) fn for_the_app(data: BTreeMap<String, String>) -> Message {
    message(String::new(), String::new(), String::new(), data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_told_apart_from_what_else_is_beside_it() {
        let data = [
            ("link", "app://boats/7"),
            ("boat", "7"),
            ("google.sent_time", "1"),
            ("gcm.message_id", "2"),
        ];
        let data = data.map(|(name, value)| (name.into(), value.into()));
        let told = message("7".into(), "Ana".into(), String::new(), data.into());
        assert_eq!(told.link.as_deref(), Some("app://boats/7"));
        assert_eq!(told.data, BTreeMap::from([("boat".into(), "7".into())]));
        assert!(!told.is_only_for_the_app());
        assert!(for_the_app(told.data).is_only_for_the_app());
    }
}
