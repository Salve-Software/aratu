//! What the SDKs of an app need, as it was found once. It is kept in a file beside the `Cargo.toml` of the app, so
//! that each build has the same, on each computer.

use std::fmt::Write;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result, bail};

use super::metadata::{Dependency, Release};

pub(super) const FILE: &str = "aratu.lock";
const ABOUT: &str = "\
# What the SDKs of this app need on Android, as `aratu` found it. Keep this file with the code, for each build to have
# the same. Without it the tool looks again.
";
const ASKED: &str = "sdk";
const FOUND: &str = "file";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct KeptFile {
    pub(super) release: Release,
    pub(super) name: String,
    pub(super) sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Kept {
    pub(super) asked_for: Vec<String>,
    pub(super) files: Vec<KeptFile>,
}

impl Kept {
    pub(super) fn read(folder: &Path) -> Result<Option<Self>> {
        let file = folder.join(FILE);
        match fs::read_to_string(&file) {
            Ok(text) => Self::parse(&text)
                .map(Some)
                .with_context(|| format!("{} was changed by hand", file.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).with_context(|| file.display().to_string()),
        }
    }

    pub(super) fn write(&self, folder: &Path) -> Result<()> {
        let file = folder.join(FILE);
        fs::write(&file, self.text()).with_context(|| file.display().to_string())
    }

    fn parse(text: &str) -> Result<Self> {
        let mut kept = Self::default();
        let lines = text
            .lines()
            .filter(|line| !line.starts_with('#') && !line.is_empty());
        for line in lines {
            let words: Vec<&str> = line.split(' ').collect();
            match words[..] {
                [ASKED, sdk] => kept.asked_for.push(sdk.into()),
                [FOUND, release, name, sha256] => {
                    let Dependency {
                        artifact, version, ..
                    } = Dependency::parse(release)?;
                    let version = version.with_context(|| line.to_owned())?;
                    kept.files.push(KeptFile {
                        release: Release { artifact, version },
                        name: name.into(),
                        sha256: sha256.into(),
                    });
                }
                _ => bail!("{line:?} is no line of it"),
            }
        }
        Ok(kept)
    }

    fn text(&self) -> String {
        let mut text = ABOUT.to_owned();
        for sdk in &self.asked_for {
            let _ = writeln!(text, "{ASKED} {sdk}");
        }
        for file in &self.files {
            let _ = writeln!(
                text,
                "{FOUND} {} {} {}",
                file.release, file.name, file.sha256
            );
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_read_again() {
        let text = format!(
            "{ABOUT}sdk com.example:push:1.0\nfile com.example:push:1.0 push-1.0.aar ab12\n\
             file com.example:tides-jvm:2.0-rc1 tides-jvm-2.0-rc1.jar cd34\n"
        );
        let kept = Kept::parse(&text).expect("a file of the tool");
        assert_eq!(kept.asked_for, ["com.example:push:1.0"]);
        assert_eq!(
            kept.files[1].release.to_string(),
            "com.example:tides-jvm:2.0-rc1"
        );
        assert_eq!(kept.text(), text);
        for wrong in [
            "file com.example:push:1.0",
            "<<<<<<< ours",
            "file push push.aar ab12",
        ] {
            assert!(Kept::parse(wrong).is_err(), "{wrong}");
        }
    }
}
