//! An app that the system wakes now and then: what an iPhone wants to know of it, and one time of it by hand.

use anyhow::{Result, bail, ensure};
use serde_json::Value;

use crate::background_audio::add_background_mode;
use crate::device::{self, Device};
use crate::output::status;
use crate::project::Project;

const REFRESH: &str = "aratu-refresh";
pub(crate) const FETCH: &str = "fetch";
const NAMES: &str = "BGTaskSchedulerPermittedIdentifiers";
// The one of `RefreshJob` that comes every so often.
const JOB: u32 = 0x4172_0100;

// `aratu-refresh` asks for the task by the same name.
pub(crate) fn allow(project: &mut Project) {
    if !project.dependencies.contains(REFRESH) {
        return;
    }
    add_background_mode(&mut project.ios_info, FETCH);
    let name = format!("{}.refresh", project.identifiers.apple);
    let names = project.ios_info.entry(NAMES);
    let names = names.or_insert_with(|| Value::Array(Vec::new()));
    if let Some(names) = names.as_array_mut() {
        names.push(name.into());
    }
}

pub(crate) fn wake(project: &Project, device: Option<&str>) -> Result<()> {
    ensure!(
        project.dependencies.contains(REFRESH),
        "the app does nothing while nobody sees it: add `\"refresh\"` to the `features` of `aratu` in \
         `Cargo.toml`"
    );
    let device = device::phone(device)?;
    match &device {
        Device::Desktop => bail!("no computer wakes an app: name a simulator or an emulator"),
        Device::Simulator(simulator) => simulator.wake(project)?,
        Device::Android(phone) => phone.run_job(project, JOB)?,
    }
    status("Woken", format!("on {device}"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::project::tests::project;

    #[test]
    fn an_iphone_knows_the_task_by_the_name_of_the_app() {
        let mut project = project("boats");
        allow(&mut project);
        assert!(project.ios_info.is_empty());
        project.dependencies.insert(REFRESH.into());
        project
            .ios_info
            .insert(NAMES.into(), json!(["com.example.own"]));
        allow(&mut project);
        let name = format!("{}.refresh", project.identifiers.apple);
        assert_eq!(project.ios_info[NAMES], json!(["com.example.own", name]));
        assert_eq!(project.ios_info["UIBackgroundModes"], json!([FETCH]));
    }
}
