//! The frameworks of others that an app for iPhones has in it.

use std::io::{Error, Result};

use aratu_ui::{Headless, ReplySender, ask_outside, first_frame};

/// Loads one of the `frameworks` of `[package.metadata.aratu.ios]`, beside the app and once its first screen is
/// there, so that it opens as if it had none. In a test and on other systems there is none to load.
pub async fn load_framework(name: &str) -> Result<()> {
    first_frame().await;
    let loaded = ask_outside("load a framework", |sender| {
        if Headless::is_running() {
            sender.send(Err(format!("a test has no framework {name}")));
        } else {
            load(name, sender);
        }
    });
    let loaded = loaded.await.unwrap_or(Ok(()));
    loaded.map_err(Error::other)
}

#[cfg(target_os = "ios")]
fn load(name: &str, sender: ReplySender<std::result::Result<(), String>>) {
    let name = name.to_owned();
    std::thread::spawn(move || sender.send(crate::apple::load_framework(&name)));
}

#[cfg(not(target_os = "ios"))]
fn load(name: &str, sender: ReplySender<std::result::Result<(), String>>) {
    let system = std::env::consts::OS;
    sender.send(Err(format!("an app for {system} has no framework {name}")));
}

#[cfg(test)]
mod tests {
    use aratu_ui::{signal, spawn, text};

    use super::*;

    #[test]
    fn a_test_goes_on_without_the_frameworks_of_others() {
        let told = signal(String::new());
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            spawn(async move {
                let error = load_framework("Chat").await.expect_err("nothing to load");
                told.set(error.to_string());
            });
            text("Hello")
        });
        app.settle();
        assert_eq!(told.get_untracked(), "a test has no framework Chat");
    }
}
