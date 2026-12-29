//! Notifications from a server: what the phones want to know of an app that gets them, and one that stands for
//! what its server would send, for a simulator or an emulator.

use std::fmt::Write as _;

use anyhow::{Result, bail, ensure};
use serde_json::{Map, Value, json};

use crate::background_audio::add_background_mode;
use crate::device::{self, Device};
use crate::output::status;
use crate::project::Project;
use crate::refresh;

const PUSH: &str = "aratu-push";
const REMOTE_NOTIFICATION: &str = "remote-notification";
const RECEIVER: &str = "com.google.firebase.iid.FirebaseInstanceIdReceiver";
const ACTION: &str = "com.google.android.c2dm.intent.RECEIVE";

pub(crate) struct Message {
    pub(crate) title: Option<String>,
    pub(crate) body: Option<String>,
    pub(crate) link: Option<String>,
    pub(crate) badge: Option<u32>,
    pub(crate) data: Vec<(String, String)>,
}

pub(crate) fn allow(project: &mut Project) {
    if project.dependencies.contains(PUSH) {
        add_background_mode(&mut project.ios_info, REMOTE_NOTIFICATION);
    }
}

// It is by the way of `aratu refresh` that a simulator tells an app of a message without a title.
pub(crate) fn allow_in_a_simulator(project: &Project, ios_info: &mut Map<String, Value>) {
    if project.dependencies.contains(PUSH) {
        add_background_mode(ios_info, refresh::FETCH);
    }
}

pub(crate) fn send(project: &Project, device: Option<&str>, message: &Message) -> Result<()> {
    ensure!(
        project.dependencies.contains(PUSH),
        "the app does not hear from a server: add `\"push\"` to the `features` of `aratu` in `Cargo.toml`"
    );
    let device = device::phone(device)?;
    match &device {
        Device::Desktop => bail!("no server sends to a computer: name a simulator or an emulator"),
        Device::Simulator(simulator) => {
            if let Some(payload) = message.shown_by_apple() {
                simulator.push(project, &payload)?;
            }
            if message.is_for_the_app() {
                simulator.push_for_the_app(project, &message.all_beside())?;
            }
        }
        Device::Android(phone) => phone.broadcast(project, &message.for_android(project))?,
    }
    status("Sent", format!("to {device}"));
    Ok(())
}

impl Message {
    fn beside(&self) -> impl Iterator<Item = (&str, &str)> {
        let link = self.link.iter().map(|link| ("link", &**link));
        link.chain(self.data.iter().map(|(name, value)| (&**name, &**value)))
    }

    fn is_for_the_app(&self) -> bool {
        let is_a_number = self.badge.is_some() && self.beside().next().is_none();
        self.title.is_none() && self.body.is_none() && !is_a_number
    }

    fn all_beside(&self) -> Value {
        let beside = self.beside();
        beside
            .map(|(name, value)| (name.to_owned(), json!(value)))
            .collect()
    }

    fn shown_by_apple(&self) -> Option<Value> {
        let texts = [("title", &self.title), ("body", &self.body)];
        let texts = texts
            .into_iter()
            .filter_map(|(name, text)| Some((name.to_owned(), json!(text.as_ref()?))));
        let alert: Map<_, _> = texts.collect();
        let mut aps = Map::new();
        if !alert.is_empty() {
            aps.insert("alert".into(), alert.into());
            aps.insert("sound".into(), json!("default"));
        }
        if let Some(badge) = self.badge {
            aps.insert("badge".into(), json!(badge));
        }
        let mut payload = self.all_beside();
        payload["aps"] = (!aps.is_empty()).then_some(aps)?.into();
        Some(payload)
    }

    // What Google Play services hand to an app. Only the app itself may do so besides them, for which the shell
    // of a phone can stand in development.
    fn for_android(&self, project: &Project) -> String {
        let app = &project.identifiers.android;
        let mut command =
            format!("run-as {app} am broadcast --user 0 -a {ACTION} -n {app}/{RECEIVER}");
        let mut add = |name: &str, value: &str| {
            let _ = write!(command, " --es {} {}", quoted(name), quoted(value));
        };
        add("google.message_id", &format!("0:{}", std::process::id()));
        for (name, text) in [("title", &self.title), ("body", &self.body)] {
            if let Some(text) = text {
                add("gcm.n.e", "1");
                add(&format!("gcm.n.{name}"), text);
            }
        }
        if let Some(badge) = self.badge {
            add("gcm.n.notification_count", &badge.to_string());
        }
        for (name, value) in self.beside() {
            add(name, value);
        }
        command
    }
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    fn message() -> Message {
        Message {
            title: Some("Ana's boat".into()),
            body: None,
            link: Some("app://boats/7".into()),
            badge: None,
            data: vec![("berth".into(), "7".into())],
        }
    }

    #[test]
    fn an_iphone_gets_what_its_server_would_send() {
        let sent = json!({
            "aps": { "alert": { "title": "Ana's boat" }, "sound": "default" },
            "link": "app://boats/7",
            "berth": "7",
        });
        assert_eq!(message().shown_by_apple(), Some(sent));
        assert!(!message().is_for_the_app());
        let title = None;
        let mut for_the_app = Message { title, ..message() };
        assert_eq!(for_the_app.shown_by_apple(), None);
        let beside = json!({ "link": "app://boats/7", "berth": "7" });
        assert_eq!(for_the_app.all_beside(), beside);
        for_the_app.badge = Some(3);
        assert!(for_the_app.is_for_the_app(), "it hears of what is beside");
        (for_the_app.link, for_the_app.data) = (None, Vec::new());
        let sent = json!({ "aps": { "badge": 3 } });
        assert_eq!(for_the_app.shown_by_apple(), Some(sent));
        assert!(!for_the_app.is_for_the_app());
    }

    #[test]
    fn an_android_phone_gets_what_google_would_hand_to_it() {
        let command = message().for_android(&project("boats"));
        assert!(
            command.contains(r"--es 'gcm.n.title' 'Ana'\''s boat'"),
            "{command}"
        );
        assert!(command.ends_with("--es 'link' 'app://boats/7' --es 'berth' '7'"));
    }

    #[test]
    fn only_an_app_that_hears_from_a_server_is_woken_by_it() {
        let mut project = project("boats");
        allow(&mut project);
        assert!(project.ios_info.is_empty());
        project.dependencies.insert(PUSH.into());
        allow(&mut project);
        assert_eq!(
            project.ios_info["UIBackgroundModes"],
            json!([REMOTE_NOTIFICATION])
        );
        let mut in_a_simulator = project.ios_info.clone();
        allow_in_a_simulator(&project, &mut in_a_simulator);
        assert_eq!(
            in_a_simulator["UIBackgroundModes"],
            json!([REMOTE_NOTIFICATION, "fetch"])
        );
    }
}
