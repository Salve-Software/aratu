//! The iOS simulators of Xcode.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{System, bundle};
use crate::cargo::Built;
use crate::command::run;
use crate::output::status;
use crate::project::Project;

const LEFT_FOR_ARATU_PUSH: &str = "tmp/aratu-push.json";
const LONGEST_START: Duration = Duration::from_secs(20);
// `simctl` says so once it has told the app.
const NOTHING_TO_SHOW: [&str; 2] = ["UNErrorDomain, code=1401", "UNErrorDomain, code=2002"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Simulator {
    pub(crate) udid: String,
    pub(crate) name: String,
    pub(crate) system: String,
    pub(crate) is_booted: bool,
}

#[derive(Deserialize)]
struct Listed {
    devices: HashMap<String, Vec<ListedDevice>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedDevice {
    udid: String,
    name: String,
    state: String,
    #[serde(default)]
    last_used_at: String,
}

fn simctl() -> Command {
    let mut command = Command::new("xcrun");
    command.arg("simctl");
    command
}

pub(crate) fn all() -> Result<Vec<Simulator>> {
    let listed = run(simctl().args(["list", "devices", "available", "--json"]))
        .context("simulators need a Mac with Xcode")?;
    simulators_in(&listed)
}

fn simulators_in(json: &str) -> Result<Vec<Simulator>> {
    let listed: Listed = serde_json::from_str(json)?;
    let mut found = Vec::new();
    for (runtime, devices) in listed.devices {
        let Some((_, version)) = runtime.split_once("SimRuntime.iOS-") else {
            continue;
        };
        let system = format!("iOS {}", version.replace('-', "."));
        found.extend(devices.into_iter().map(|device| (system.clone(), device)));
    }
    found.sort_by_cached_key(|(_, device)| {
        let is_booted = device.state == "Booted";
        Reverse((is_booted, device.last_used_at.clone(), device.udid.clone()))
    });
    let simulators = found.into_iter().map(|(system, device)| Simulator {
        is_booted: device.state == "Booted",
        udid: device.udid,
        name: device.name,
        system,
    });
    Ok(simulators.collect())
}

impl Simulator {
    pub(crate) fn start(&mut self) -> Result<()> {
        if !self.is_booted {
            status("Starting", &self.name);
            run(simctl().args(["boot", &self.udid]))?;
            run(Command::new("open").args(["-a", "Simulator"]))?;
            run(simctl().args(["bootstatus", &self.udid]))?;
            self.is_booted = true;
        }
        Ok(())
    }

    pub(crate) fn push(&self, project: &Project, payload: &Value) -> Result<()> {
        let file = project.target_directory.join("pushed.apns");
        fs::write(&file, payload.to_string())?;
        let identifier = &project.identifiers.apple;
        let told = run(simctl().args(["push", &self.udid, identifier]).arg(file));
        let is_told = |why: &str| NOTHING_TO_SHOW.iter().any(|code| why.contains(code));
        match told {
            Err(error) if !is_told(&error.to_string()) => Err(error),
            _ => Ok(()),
        }
    }

    pub(crate) fn wake(&self, project: &Project) -> Result<()> {
        self.push(project, &json!({ "aps": { "content-available": 1 } }))
    }

    // All that a simulator tells an app is that a message without a title came.
    pub(crate) fn push_for_the_app(&self, project: &Project, data: &Value) -> Result<()> {
        let identifier = &project.identifiers.apple;
        let home = run(simctl().args(["get_app_container", &self.udid, identifier, "data"]))
            .with_context(|| format!("`aratu run ios` puts the app there first: {identifier}"))?;
        let left = Path::new(home.trim()).join(LEFT_FOR_ARATU_PUSH);
        fs::write(&left, data.to_string())?;
        self.wake(project)?;
        let began = Instant::now();
        while left.exists() {
            if began.elapsed() > LONGEST_START {
                fs::remove_file(&left)?;
                bail!(
                    "the app on {} did not take it: `aratu run ios` puts a new one there",
                    self.name
                );
            }
            sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    pub(crate) fn launch(
        &self,
        project: &Project,
        built: &Built,
        tool: SocketAddr,
    ) -> Result<Child> {
        let directory = built
            .file
            .parent()
            .context("an executable is in a directory")?;
        let system = (System::Simulator, "dev");
        let bundle = bundle::create(project, &built.file, system, directory)?;
        let identifier = &project.identifiers.apple;
        status("Installing", format!("{identifier} on {}", self.name));
        run(simctl().args(["install", &self.udid]).arg(bundle))?;
        let mut launch = simctl();
        launch.args(["launch", "--console-pty", "--terminate-running-process"]);
        launch.args([&self.udid, identifier]);
        let address = format!("SIMCTL_CHILD_{}", aratu_dev::ADDRESS_VARIABLE);
        launch.env(address, tool.to_string()).stdin(Stdio::null());
        Ok(launch.spawn()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_and_recent_simulators_come_first() {
        let json = r#"{ "devices": {
            "com.apple.CoreSimulator.SimRuntime.iOS-18-3": [
                { "udid": "A", "name": "iPhone 16", "state": "Shutdown", "lastUsedAt": "2026-01-02" }
            ],
            "com.apple.CoreSimulator.SimRuntime.watchOS-11-0": [
                { "udid": "W", "name": "Watch", "state": "Booted" }
            ],
            "com.apple.CoreSimulator.SimRuntime.iOS-27-0": [
                { "udid": "B", "name": "iPad", "state": "Shutdown" },
                { "udid": "C", "name": "iPhone 18", "state": "Booted" }
            ]
        } }"#;
        let simulators = simulators_in(json).expect("a list");
        let names: Vec<_> = simulators
            .iter()
            .map(|simulator| &*simulator.name)
            .collect();
        assert_eq!(names, ["iPhone 18", "iPhone 16", "iPad"]);
        assert_eq!(simulators[0].system, "iOS 27.0");
        assert!(simulators[0].is_booted && !simulators[1].is_booted);
    }
}
