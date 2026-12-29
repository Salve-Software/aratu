//! What the phones want to know of an app that is heard while nobody sees it.

use anyhow::{Result, ensure};
use serde_json::{Map, Value};

use crate::project::Project;

const MEDIA: &str = "aratu-media";
const SERVICE: &str = include_str!("../templates/playback-service.xml");
const PERMISSIONS: [&str; 3] = [
    "android.permission.FOREGROUND_SERVICE",
    "android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK",
    "android.permission.WAKE_LOCK",
];
const BACKGROUND_MODES: &str = "UIBackgroundModes";
const AUDIO: &str = "audio";

pub(crate) fn allow(project: &mut Project) -> Result<()> {
    ensure!(
        project.dependencies.contains(MEDIA),
        "`background-audio = true` in `[package.metadata.aratu]` is for an app that plays something: \
         add `\"media\"` to the `features` of `aratu` in `Cargo.toml`"
    );
    project.permissions.extend(PERMISSIONS.map(Into::into));
    project.application_elements.push_str(SERVICE);
    add_background_mode(&mut project.ios_info, AUDIO);
    Ok(())
}

pub(crate) fn add_background_mode(ios_info: &mut Map<String, Value>, added: &str) {
    let modes = ios_info.entry(BACKGROUND_MODES);
    let modes = modes.or_insert_with(|| Value::Array(Vec::new()));
    if let Some(modes) = modes.as_array_mut()
        && !modes.iter().any(|mode| mode == added)
    {
        modes.push(added.into());
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::project::tests::project;

    #[test]
    fn a_phone_is_told_of_an_app_that_is_heard_out_of_sight() {
        let mut project = project("radio");
        project.dependencies.insert(MEDIA.into());
        let modes = json!(["fetch"]);
        project.ios_info.insert(BACKGROUND_MODES.into(), modes);
        allow(&mut project).expect("it has a player");
        assert!(project.application_elements.contains("PlaybackService"));
        assert!(project.permissions.contains(PERMISSIONS[0]));
        assert_eq!(
            project.ios_info[BACKGROUND_MODES],
            json!(["fetch", "audio"])
        );
        allow(&mut project).expect("it has a player");
        assert_eq!(
            project.ios_info[BACKGROUND_MODES],
            json!(["fetch", "audio"])
        );
    }

    #[test]
    fn an_app_that_plays_nothing_is_told_the_feature() {
        let refused = allow(&mut project("notes")).expect_err("it has no player");
        assert!(
            refused
                .to_string()
                .contains("add `\"media\"` to the `features`")
        );
    }
}
