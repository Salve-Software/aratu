//! What a server has sent.

use std::collections::BTreeMap;

use aratu_notifications::Notification;
use serde::{Deserialize, Serialize};

/// What a server sent while the app was open. One without a `title` is only for the app.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// What `cancel`, of `notifications`, takes it away by. The server may choose it.
    pub id: String,
    pub title: String,
    pub body: String,
    /// What opens the app as the notification is tapped: `link` in the data of the message.
    pub link: Option<String>,
    /// What else the server put beside it.
    pub data: BTreeMap<String, String>,
}

impl Message {
    pub(crate) fn is_only_for_the_app(&self) -> bool {
        self.title.is_empty() && self.body.is_empty()
    }

    pub(crate) fn show(self) {
        if self.is_only_for_the_app() {
            return;
        }
        let mut notification = Notification::new(self.title).body(self.body);
        if !self.id.is_empty() {
            notification = notification.id(self.id);
        }
        if let Some(link) = self.link {
            notification = notification.link(link);
        }
        notification.show();
    }
}
