//! Updates that do not go through a store: an app that takes them, and what they are made of.

pub(crate) mod base;
pub(crate) mod kept;
pub(crate) mod keys;
pub(crate) mod lists;
mod natives;
mod parts;
pub(crate) mod patch;
mod trial;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use aratu_patch::Key;
use aratu_patch::make::FOR_LLVM;
use serde::Deserialize;

use crate::cargo::Toolchain;
use crate::order::name_with_crates;
use crate::project::Project;
use crate::{Destination, Platform, android, apple, linker};

const CRATE: &str = "aratu-updates";
const FEATURE: &str = "aratu/updates-entry";
const TOLD: &str = "ARATU_UPDATES";
const ENTRY_ON_APPLE: &str = "-Wl,-e,_aratu_main";
// Two builds can only be compared if a compiler saw all of the app at once, and nothing can be data that a panic
// goes through.
const PROFILE: [&str; 3] = ["lto='fat'", "codegen-units=1", "panic='abort'"];
const MAC: &str = if cfg!(target_arch = "aarch64") {
    "aarch64-apple-darwin"
} else {
    "x86_64-apple-darwin"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kind<'a> {
    pub(crate) platform: Platform,
    pub(crate) to: Destination,
    pub(crate) profile: &'a str,
}

// Which build an update is for, and where it goes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asked<'a> {
    pub(crate) platform: Platform,
    pub(crate) base: Option<&'a Path>,
    pub(crate) folder: Option<&'a Path>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Settings {
    pub(crate) address: String,
    pub(crate) key: String,
}

impl Kind<'_> {
    fn made_for(self) -> &'static str {
        match (self.platform, self.to) {
            (Platform::Android, _) => "android",
            (Platform::Ios, Destination::Store) => "ios",
            (Platform::Ios, _) => "ios-simulator",
            (Platform::Desktop, _) => "macos",
        }
    }

    fn target(self) -> &'static str {
        match (self.platform, self.to) {
            (Platform::Android, _) => android::ARM,
            (Platform::Ios, Destination::Store) => apple::PHONE,
            (Platform::Ios, _) => apple::SIMULATOR,
            (Platform::Desktop, _) => MAC,
        }
    }
}

impl Settings {
    fn check(&self) -> Result<()> {
        let is_safe = self.address.starts_with("https://");
        let is_own = ["http://localhost", "http://127.0.0.1", "http://10.0.2.2"];
        let is_own = is_own.iter().any(|start| self.address.starts_with(start));
        ensure!(
            (is_safe || is_own) && !self.address.contains(' '),
            "the `address` of the updates has to begin with `https://`: {}",
            self.address
        );
        let key = self.key.parse::<Key>();
        key.map(drop).with_context(|| {
            format!(
                "the `key` of the updates is not one that `aratu updates key` wrote: {}",
                self.key
            )
        })
    }
}

pub(crate) fn settings_of(project: &Project) -> Result<Option<&Settings>> {
    match (&project.updates, project.dependencies.contains(CRATE)) {
        (None, false) => Ok(None),
        (Some(settings), true) => {
            settings.check()?;
            Ok(Some(settings))
        }
        (Some(_), false) => bail!(
            "`[package.metadata.aratu.updates]` says where updates are, and the app takes none: it needs \
             `features = [\"updates\"]` of `aratu`"
        ),
        (None, true) => bail!(
            "the app takes updates, and `Cargo.toml` does not say from where: `aratu updates key` tells \
             what it needs"
        ),
    }
}

pub(crate) fn enter_by_them(
    toolchain: &mut Toolchain,
    project: &Project,
    profile: &str,
) -> Result<Option<PathBuf>> {
    let Some(settings) = settings_of(project)? else {
        return Ok(None);
    };
    let target = toolchain.target.unwrap_or(MAC);
    let is_android = target.contains("-android");
    if !is_android && !target.contains("-apple-") {
        return Ok(None);
    }
    let app = if is_android {
        &project.identifiers.android
    } else {
        &project.identifiers.apple
    };
    let told = format!("{app} {} {}", settings.key, settings.address);
    toolchain.environment.push((TOLD.into(), told.into()));
    toolchain.features.push(FEATURE);
    let profile_of_app = PROFILE.map(|setting| format!("profile.{profile}.{setting}"));
    toolchain.config.extend(profile_of_app);
    toolchain.for_llvm.extend(FOR_LLVM);
    if !is_android {
        ensure!(
            !project.is_a_library_too,
            "an app that takes updates has no `crate-type` in `Cargo.toml`: the tool asks for what each \
             system needs"
        );
        name_with_crates(toolchain, target);
        linker::stand_before(toolchain, target, "cc".into())?;
        toolchain.link_arguments.push(ENTRY_ON_APPLE.into());
    }
    let folder = kept::folder_for(project, target, profile)?;
    let argument = format!("{}{}", kept::KEPT_IN, folder.display());
    toolchain.link_arguments.push(argument);
    Ok(Some(folder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    fn settings(address: &str) -> Settings {
        Settings {
            address: address.into(),
            key: "ab".repeat(32),
        }
    }

    #[test]
    fn an_app_says_that_it_takes_updates_and_from_where() {
        let mut project = project("boats");
        assert_eq!(settings_of(&project).expect("an app without them"), None);
        project.updates = Some(settings("https://example.com/updates"));
        let told = settings_of(&project).expect_err("it takes none");
        assert!(told.to_string().contains("features = [\"updates\"]"));
        project.dependencies.insert(CRATE.into());
        assert!(settings_of(&project).expect("both are there").is_some());
        project.updates = None;
        let told = settings_of(&project).expect_err("from nowhere");
        assert!(told.to_string().contains("aratu updates key"), "{told}");
    }

    #[test]
    fn updates_come_from_an_address_that_nobody_reads_along() {
        for (address, is_right) in [
            ("https://example.com/updates", true),
            ("http://10.0.2.2:8080", true),
            ("http://example.com/updates", false),
            ("https://example.com/my updates", false),
        ] {
            assert_eq!(settings(address).check().is_ok(), is_right, "{address}");
        }
        let mut wrong = settings("https://example.com");
        wrong.key.pop();
        assert!(wrong.check().is_err());
    }

    #[test]
    fn an_app_for_a_phone_is_entered_by_its_updates() {
        let mut project = project("boats");
        project.updates = Some(settings("https://example.com/updates"));
        project.dependencies.insert(CRATE.into());
        project.target_directory = std::env::temp_dir().join("aratu-boats");
        let mut toolchain = Toolchain {
            target: Some("aarch64-apple-ios"),
            ..Toolchain::default()
        };
        let folder = enter_by_them(&mut toolchain, &project, "release").expect("an app");
        assert!(folder.is_some());
        assert_eq!(toolchain.link_arguments[0], ENTRY_ON_APPLE);
        assert_eq!(toolchain.features, [FEATURE]);
        let key = "ab".repeat(32);
        let told = format!("com.example.boats {key} https://example.com/updates");
        let environment = &toolchain.environment;
        assert!(environment.contains(&(TOLD.into(), told.into())));
        let panic = "profile.release.panic='abort'".to_owned();
        assert!(toolchain.config.contains(&panic));
        let has_crates = |config: &String| config.contains("symbol-mangling-version=v0");
        assert!(toolchain.config.iter().any(has_crates));
    }
}
