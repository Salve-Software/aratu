//! The devices where an app can run.

use std::fmt;
use std::fs;
use std::net::SocketAddr;
use std::path::Path;
use std::process::Child;

use anyhow::{Result, bail};

use crate::android::device::AndroidDevice;
use crate::apple::simulator::Simulator;
use crate::cargo::{Built, Output, Toolchain};
use crate::project::Project;
use crate::{Platform, android, apple, desktop};

#[derive(Clone, Debug)]
pub(crate) enum Device {
    Desktop,
    Simulator(Simulator),
    Android(AndroidDevice),
}

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let is_running = self.is_running();
        let (name, platform) = match self {
            Self::Desktop => ("desktop".to_owned(), "this computer"),
            Self::Simulator(simulator) => (simulator.name.clone(), &*simulator.system),
            Self::Android(device) => (device.to_string(), "Android"),
        };
        if !f.alternate() {
            return f.write_str(&name);
        }
        let state = if is_running { "" } else { ", not started" };
        write!(f, "{name} ({platform}{state})")
    }
}

impl Device {
    fn is_running(&self) -> bool {
        match self {
            Self::Desktop => true,
            Self::Simulator(simulator) => simulator.is_booted,
            Self::Android(device) => device.serial.is_some(),
        }
    }

    fn is_named(&self, name: &str) -> bool {
        let name = name.to_lowercase().replace('_', " ");
        self.to_string().to_lowercase().contains(&name) || self.id() == name
    }

    fn id(&self) -> String {
        match self {
            Self::Desktop => String::new(),
            Self::Simulator(simulator) => simulator.udid.to_lowercase(),
            Self::Android(device) => device.serial.clone().unwrap_or_default(),
        }
    }

    pub(crate) fn system(&self) -> String {
        match self {
            Self::Desktop => "a window".to_owned(),
            Self::Simulator(simulator) => format!("a simulator with {}", simulator.system),
            Self::Android(device) => device.system(),
        }
    }

    pub(crate) fn start(&mut self) -> Result<()> {
        match self {
            Self::Desktop => Ok(()),
            Self::Simulator(simulator) => simulator.start(),
            Self::Android(device) => device.start(),
        }
    }

    pub(crate) fn toolchain(&self, project: &Project) -> Result<Toolchain> {
        match self {
            Self::Desktop if cfg!(target_os = "macos") => Ok(apple::desktop_toolchain()),
            Self::Desktop => Ok(Toolchain::default()),
            Self::Simulator(_) => {
                project.identifiers.check(Platform::Ios)?;
                apple::development_toolchain(project)
            }
            Self::Android(device) => {
                project.identifiers.check(Platform::Android)?;
                android::toolchain(device.target()?)
            }
        }
    }

    pub(crate) fn copy_file(&self, from: &Path, to: &Path) -> Result<()> {
        match self {
            Self::Desktop | Self::Simulator(_) => Ok(fs::copy(from, to).map(drop)?),
            Self::Android(device) => device.copy_file(from, to),
        }
    }

    pub(crate) fn output(&self) -> Output {
        match self {
            Self::Desktop | Self::Simulator(_) => Output::Executable,
            Self::Android(_) => Output::Library,
        }
    }

    pub(crate) fn launch(
        &self,
        project: &Project,
        toolchain: &Toolchain,
        built: &Built,
        tool: SocketAddr,
    ) -> Result<Child> {
        match self {
            Self::Desktop => {
                let address = (aratu_dev::ADDRESS_VARIABLE, tool.to_string().into());
                desktop::launch(toolchain, built, &[address])
            }
            Self::Simulator(simulator) => simulator.launch(project, built, tool),
            Self::Android(device) => device.launch(project, toolchain, built, tool),
        }
    }
}

pub(crate) fn all() -> Vec<Device> {
    let simulators = apple::simulator::all().unwrap_or_default();
    let androids = android::device::all().unwrap_or_default();
    let mut devices = vec![Device::Desktop];
    devices.extend(simulators.into_iter().map(Device::Simulator));
    devices.extend(androids.into_iter().map(Device::Android));
    devices
}

pub(crate) fn phone(name: Option<&str>) -> Result<Device> {
    name.map_or_else(running_phone, find)
}

fn running_phone() -> Result<Device> {
    let is_phone = |device: &Device| !matches!(device, Device::Desktop) && device.is_running();
    match all().into_iter().find(is_phone) {
        Some(phone) => Ok(phone),
        None => bail!("no simulator or emulator runs: `aratu run ios` starts one with the app"),
    }
}

pub(crate) fn find(query: &str) -> Result<Device> {
    let candidates = match query {
        "desktop" | "mac" | "macos" | "linux" | "windows" => vec![Device::Desktop],
        "ios" => apple::simulator::all()?
            .into_iter()
            .map(Device::Simulator)
            .collect(),
        "android" => android::device::all()?
            .into_iter()
            .map(Device::Android)
            .collect(),
        name => all()
            .into_iter()
            .filter(|device| device.is_named(name))
            .collect(),
    };
    let running = candidates.iter().position(Device::is_running).unwrap_or(0);
    match candidates.into_iter().nth(running) {
        Some(device) => Ok(device),
        None => bail!("no device for {query:?}: `aratu devices` lists them"),
    }
}
