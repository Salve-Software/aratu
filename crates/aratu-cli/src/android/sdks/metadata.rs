//! What an artifact needs, as its maker told the repository: for Gradle, or else for Maven.

use std::collections::BTreeSet;
use std::fmt;

use anyhow::{Context, Result, bail};

use super::version::{Range, Version};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Artifact {
    pub(super) group: String,
    pub(super) name: String,
}

impl Artifact {
    pub(super) fn new(group: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            group: group.into(),
            name: name.into(),
        }
    }
}

impl fmt::Display for Artifact {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}", self.group, self.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Release {
    pub(super) artifact: Artifact,
    pub(super) version: Version,
}

impl fmt::Display for Release {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}:{}", self.artifact, self.version)
    }
}

// Of all artifacts of a group or by a name, where the other one is `None`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Excluded {
    group: Option<String>,
    name: Option<String>,
}

impl Excluded {
    pub(super) fn new(group: Option<&str>, name: Option<&str>) -> Self {
        let given = |part: Option<&str>| part.filter(|part| *part != "*").map(Into::into);
        Self {
            group: given(group),
            name: given(name),
        }
    }

    pub(super) fn is(&self, artifact: &Artifact) -> bool {
        let is = |own: &Option<String>, other: &str| own.as_ref().is_none_or(|own| own == other);
        is(&self.group, &artifact.group) && is(&self.name, &artifact.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dependency {
    pub(super) artifact: Artifact,
    pub(super) version: Option<Version>,
    pub(super) range: Option<Range>,
    pub(super) excluded: BTreeSet<Excluded>,
}

impl Dependency {
    // Of `group:name:version`, or of `group:name` where a list of versions names one. What follows an `@` tells
    // Gradle the kind of its file.
    pub(super) fn parse(text: &str) -> Result<Self> {
        let whole = text.split('@').next().unwrap_or_default();
        let parts: Vec<&str> = whole.split(':').map(str::trim).collect();
        let is_whole = parts.iter().all(|part| !part.is_empty());
        let (artifact, version) = match parts[..] {
            [group, name] if is_whole => (Artifact::new(group, name), None),
            [group, name, version] if is_whole => {
                let version = Version::read(version).context("it has no version");
                (Artifact::new(group, name), Some(version?))
            }
            _ => bail!(
                "{text:?} in `sdks` is no artifact: it is written as \
                 `com.example:boats:1.2.0`, or as the path of an `.aar`"
            ),
        };
        Ok(Self {
            artifact,
            version,
            range: None,
            excluded: BTreeSet::new(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Needs {
    pub(super) dependencies: Vec<Dependency>,
    pub(super) constraints: Vec<Release>,
    pub(super) file: Option<String>,
}
