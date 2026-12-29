//! Finds the tools of Android on this computer.

use std::borrow::Cow;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow};

pub(crate) struct Sdk(PathBuf);

impl Sdk {
    pub(crate) fn find() -> Result<Self> {
        let variable = |name: &str| env::var_os(name).map(PathBuf::from);
        let home = env::home_dir().unwrap_or_default();
        let places = [
            variable("ANDROID_HOME"),
            variable("ANDROID_SDK_ROOT"),
            Some(home.join("Library/Android/sdk")),
            Some(home.join("Android/Sdk")),
            variable("LOCALAPPDATA").map(|local| local.join("Android/Sdk")),
        ];
        let mut places = places.into_iter().flatten();
        let found = places.find(|place| place.join("platform-tools").is_dir());
        found.map(Self).context(
            "the Android SDK was not found: install Android Studio, or set ANDROID_HOME to it",
        )
    }

    pub(crate) fn directory(&self) -> &Path {
        &self.0
    }

    pub(crate) fn adb(&self) -> Command {
        Command::new(tool(&self.0.join("platform-tools"), "adb"))
    }

    pub(crate) fn emulator(&self) -> Command {
        Command::new(tool(&self.0.join("emulator"), "emulator"))
    }

    pub(crate) fn build_tool(&self, name: &str) -> Result<Command> {
        let mut command = Command::new(tool(&self.build_tools(name)?, name));
        command.envs(java_home().map(|home| ("JAVA_HOME", home)));
        Ok(command)
    }

    fn build_tools(&self, name: &str) -> Result<PathBuf> {
        let has_tool = |directory: &Path| tool(directory, name).exists();
        let newest = newest(&self.0.join("build-tools"), has_tool);
        newest.ok_or_else(|| self.missing("Android SDK Build-Tools"))
    }

    // The archive of the converter has the shrinker too.
    pub(crate) fn shrinker(&self) -> Result<PathBuf> {
        Ok(self.build_tools("d8")?.join("lib/d8.jar"))
    }

    pub(crate) fn android_jar(&self) -> Result<PathBuf> {
        let has_jar = |directory: &Path| directory.join("android.jar").exists();
        let platform = newest(&self.0.join("platforms"), has_jar);
        let platform = platform.ok_or_else(|| self.missing("Android SDK Platform"))?;
        Ok(platform.join("android.jar"))
    }

    pub(crate) fn compilers(&self) -> Result<PathBuf> {
        let bin_of = |ndk: &Path| {
            let hosts = fs::read_dir(ndk.join("toolchains/llvm/prebuilt")).ok()?;
            hosts
                .flatten()
                .map(|host| host.path().join("bin"))
                .find(|bin| bin.is_dir())
        };
        let chosen = env::var_os("ANDROID_NDK_HOME").map(PathBuf::from);
        let ndk = chosen.or_else(|| newest(&self.0.join("ndk"), |ndk| bin_of(ndk).is_some()));
        ndk.as_deref()
            .and_then(bin_of)
            .ok_or_else(|| self.missing("NDK (Side by side)"))
    }

    fn missing(&self, component: &str) -> anyhow::Error {
        let directory = self.0.display();
        anyhow!(
            "no \"{component}\" in {directory}: install it with the SDK Manager of Android Studio"
        )
    }
}

pub(crate) fn java_tool(name: &str) -> Command {
    match java_home() {
        Some(home) => Command::new(tool(&home.join("bin"), name)),
        None => Command::new(name),
    }
}

fn java_home() -> Option<PathBuf> {
    if let Some(home) = env::var_os("JAVA_HOME") {
        return Some(home.into());
    }
    let is_installed = Command::new("javac").arg("-version").output();
    if is_installed.is_ok_and(|output| output.status.success()) {
        return None;
    }
    let studio = Path::new("/Applications/Android Studio.app/Contents/jbr/Contents/Home");
    studio.exists().then(|| studio.to_owned())
}

pub(crate) fn tool(directory: &Path, name: &str) -> PathBuf {
    let plain = directory.join(name);
    let on_windows =
        ["exe", "bat", "cmd"].map(|extension| directory.join(format!("{name}.{extension}")));
    on_windows
        .into_iter()
        .find(|path| path.exists())
        .unwrap_or(plain)
}

fn newest(directory: &Path, is_complete: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let versions = fs::read_dir(directory)
        .ok()?
        .flatten()
        .map(|entry| entry.path());
    versions
        .filter(|path| is_complete(path))
        .max_by_key(|path| (!is_preview(path), version_of(path)))
}

fn is_preview(directory: &Path) -> bool {
    let name = name_of(directory);
    ["beta", "rc", "preview"]
        .iter()
        .any(|word| name.contains(word))
}

fn version_of(directory: &Path) -> Vec<u64> {
    let name = name_of(directory);
    let numbers = name.split(|letter: char| !letter.is_ascii_digit());
    numbers.filter_map(|number| number.parse().ok()).collect()
}

fn name_of(directory: &Path) -> Cow<'_, str> {
    directory.file_name().unwrap_or_default().to_string_lossy()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        let version = |name: &str| version_of(Path::new(name));
        assert!(version("sdk/platforms/android-37.0") > version("sdk/platforms/android-9"));
        assert!(version("ndk/27.1.12297006") > version("ndk/27.0.12077973"));
        assert!(version("ndk/27.0.12077973") > version("ndk/9.3"));
    }

    #[test]
    fn a_preview_is_only_taken_if_there_is_nothing_else() {
        let folder = env::temp_dir().join(format!("aratu-sdk-{}", std::process::id()));
        let install = |name: &str| fs::create_dir_all(folder.join(name)).expect("a folder");
        let newest = || {
            let path = newest(&folder, |_| true).expect("a version");
            name_of(&path).into_owned()
        };
        install("android-38.0-beta1");
        assert_eq!(newest(), "android-38.0-beta1");
        install("android-37.0");
        assert_eq!(newest(), "android-37.0");
        install("android-37.2-ext25");
        install("android-37.2-beta3");
        assert_eq!(newest(), "android-37.2-ext25");
        fs::remove_dir_all(&folder).expect("the folder of this test");
    }
}
