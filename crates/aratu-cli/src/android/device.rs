//! Phones and emulators.

use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use super::apk;
use super::package::{Contents, check_entries};
use super::sdk::Sdk;
use super::{ARM, INTEL, abi_of};
use crate::cargo::{Built, Toolchain};
use crate::command::run;
use crate::output::status;
use crate::project::Project;

const BOOT_TIMEOUT: Duration = Duration::from_mins(3);
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AndroidDevice {
    pub(crate) name: String,
    pub(crate) serial: Option<String>,
}

pub(crate) fn all() -> Result<Vec<AndroidDevice>> {
    let sdk = Sdk::find()?;
    let listed = run(sdk.adb().args(["devices", "-l"]))?;
    let mut devices: Vec<AndroidDevice> = listed.lines().filter_map(connected).collect();
    for device in &mut devices {
        let answer = run(device.adb(&sdk).args(["emu", "avd", "name"]));
        if let Some(name) = answer
            .ok()
            .and_then(|answer| answer.lines().next().map(str::to_owned))
        {
            device.name = name;
        }
    }
    let emulators = run(sdk.emulator().arg("-list-avds")).unwrap_or_default();
    for name in emulators.lines().filter(|line| !line.contains(' ')) {
        if devices.iter().all(|device| device.name != name) {
            let name = name.to_owned();
            devices.push(AndroidDevice { name, serial: None });
        }
    }
    Ok(devices)
}

fn connected(line: &str) -> Option<AndroidDevice> {
    let mut words = line.split_whitespace();
    let serial = words.next()?;
    if words.next()? != "device" {
        return None;
    }
    let model = words.find_map(|word| word.strip_prefix("model:"));
    Some(AndroidDevice {
        name: model.unwrap_or(serial).to_owned(),
        serial: Some(serial.to_owned()),
    })
}

impl AndroidDevice {
    fn adb(&self, sdk: &Sdk) -> Command {
        let mut adb = sdk.adb();
        if let Some(serial) = &self.serial {
            adb.args(["-s", serial]);
        }
        adb
    }

    fn property(&self, sdk: &Sdk, name: &str) -> Result<String> {
        let value = run(self.adb(sdk).args(["shell", "getprop", name]))?;
        Ok(value.trim().to_owned())
    }

    pub(crate) fn system(&self) -> String {
        let version = Sdk::find().and_then(|sdk| self.property(&sdk, "ro.build.version.release"));
        let is_emulator =
            (self.serial.as_ref()).is_some_and(|serial| serial.starts_with("emulator"));
        let kind = if is_emulator {
            "an emulator"
        } else {
            "a phone"
        };
        format!("{kind} with Android {}", version.unwrap_or_default())
    }

    pub(crate) fn start(&mut self) -> Result<()> {
        if self.serial.is_some() {
            return Ok(());
        }
        let sdk = Sdk::find()?;
        status("Starting", &self);
        sdk.emulator()
            .args(["-avd", &self.name])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("cannot start the emulator")?;
        let began = Instant::now();
        while began.elapsed() < BOOT_TIMEOUT {
            sleep(Duration::from_secs(1));
            let is_this =
                |device: &AndroidDevice| device.name == self.name && device.serial.is_some();
            if let Some(device) = all()?.into_iter().find(is_this)
                && device
                    .property(&sdk, "sys.boot_completed")
                    .is_ok_and(|value| value == "1")
            {
                *self = device;
                return Ok(());
            }
        }
        bail!(
            "{} did not start in {} minutes",
            self.name,
            BOOT_TIMEOUT.as_secs() / 60
        )
    }

    pub(crate) fn copy_file(&self, from: &Path, to: &Path) -> Result<()> {
        let mut pull = self.adb(&Sdk::find()?);
        run(pull.arg("pull").args([from, to])).map(drop)
    }

    pub(crate) fn broadcast(&self, project: &Project, command: &str) -> Result<()> {
        let told = run(self.adb(&Sdk::find()?).args(["shell", command]));
        told.map(drop).with_context(|| {
            let app = &project.identifiers.android;
            format!(
                "only an app that `aratu run android` opened, and that is there, gets it: {app}"
            )
        })
    }

    pub(crate) fn run_job(&self, project: &Project, job: u32) -> Result<()> {
        let app = &project.identifiers.android;
        let command = format!("cmd jobscheduler run -f {app} {job}");
        let ran = run(self.adb(&Sdk::find()?).args(["shell", &command]));
        ran.map(drop).with_context(|| {
            format!("{app} has to call `refresh_every`, and to be opened once, for this")
        })
    }

    pub(crate) fn target(&self) -> Result<&'static str> {
        match &*self.property(&Sdk::find()?, "ro.product.cpu.abi")? {
            "arm64-v8a" => Ok(ARM),
            "x86_64" => Ok(INTEL),
            abi => bail!("{self} has a processor that is not supported: {abi}"),
        }
    }

    pub(crate) fn launch(
        &self,
        project: &Project,
        toolchain: &Toolchain,
        built: &Built,
        tool: SocketAddr,
    ) -> Result<Child> {
        let sdk = Sdk::find()?;
        let apk = pack_for_development(project, toolchain, built, &sdk)?;
        let identifier = &project.identifiers.android;
        status("Installing", format!("{identifier} on {self}"));
        self.install(&sdk, identifier, &apk)?;
        if !project.web_links.is_empty() {
            self.take_web_links(&sdk, identifier);
        }
        let port = format!("tcp:{}", tool.port());
        run(self.adb(&sdk).args(["reverse", &port, &port]))?;
        self.open(&sdk, project, tool)
    }

    // The system opens an app again by itself when it is replaced while on the screen.
    fn install(&self, sdk: &Sdk, identifier: &str, apk: &Path) -> Result<()> {
        run(self
            .adb(sdk)
            .args(["shell", "am", "force-stop", identifier]))?;
        run(self.adb(sdk).args(["install", "-r"]).arg(apk)).map(drop)
    }

    // For development, whether the site agrees already or not. Android 11 asks the user by itself.
    fn take_web_links(&self, sdk: &Sdk, identifier: &str) {
        let mut approve = self.adb(sdk);
        approve.args(["shell", "pm", "set-app-links", "--package", identifier]);
        let _ = run(approve.args(["1", "all"]));
    }

    fn open(&self, sdk: &Sdk, project: &Project, tool: SocketAddr) -> Result<Child> {
        run(self.adb(sdk).args(["logcat", "-b", "crash", "-c"]))?;
        let identifier = &project.identifiers.android;
        let activity = format!("{identifier}/{}", project.activity);
        let environment = format!(
            "{}={tool},TMPDIR=/data/data/{identifier}/cache",
            aratu_dev::ADDRESS_VARIABLE
        );
        let mut start = self.adb(sdk);
        start.args(["shell", "am", "start", "-W", "-n", &activity]);
        run(start.args(["--esa", "aratu.environment", &environment]))?;

        let Ok(process) = run(self.adb(sdk).args(["shell", "pidof", identifier])) else {
            let log = run(self
                .adb(sdk)
                .args(["logcat", "-d", "-b", "crash", "-v", "raw"]))?;
            bail!("{identifier} crashed when it opened:\n{log}");
        };
        let mut log = self.adb(sdk);
        log.args(["logcat", "-v", "raw", "--pid", process.trim()]);
        log.args(["-s", "RustStdoutStderr", "AndroidRuntime:E", "DEBUG:F"]);
        Ok(log.stdin(Stdio::null()).spawn()?)
    }
}

impl fmt::Display for AndroidDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name.replace('_', " "))
    }
}

fn pack_for_development(
    project: &Project,
    toolchain: &Toolchain,
    built: &Built,
    sdk: &Sdk,
) -> Result<PathBuf> {
    check_entries(project, &built.file)?;
    let directory = built.file.parent().context("a library is in a directory")?;
    let mut libraries = vec![built.file.clone()];
    libraries.extend(built.framework.clone());
    libraries.push(toolchain.standard_library()?);
    let contents = Contents {
        libraries,
        abi: abi_of(toolchain.target.unwrap_or(ARM)),
        is_debuggable: true,
    };
    apk::pack(project, sdk, &contents, directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_devices_that_are_ready_are_listed() {
        let listed = "List of devices attached\n\
            emulator-5554 device product:sdk model:sdk_gphone64_arm64 device:emu64a transport_id:9\n\
            R5CT1 unauthorized transport_id:2\n\
            R5CT2 device\n\n";
        let devices: Vec<_> = listed.lines().filter_map(connected).collect();
        let names: Vec<_> = devices.iter().map(|device| &*device.name).collect();
        assert_eq!(names, ["sdk_gphone64_arm64", "R5CT2"]);
        assert_eq!(devices[1].serial.as_deref(), Some("R5CT2"));
    }
}
