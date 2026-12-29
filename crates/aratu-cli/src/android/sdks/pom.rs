//! The project object model of Maven: <https://maven.apache.org/pom.html>

use std::collections::BTreeMap;

use anyhow::{Result, bail};

use super::metadata::{Artifact, Dependency, Excluded, Needs, Release};
use super::version::{Range, Version};
use crate::android::xml::Element;

const HAS_MODULE: &str = "do_not_remove: published-with-gradle-metadata";
const MOST_NESTED: usize = 8;

pub(super) fn has_module(pom: &str) -> bool {
    pom.contains(HAS_MODULE)
}

#[derive(Clone, Default)]
pub(super) struct Pom {
    properties: BTreeMap<String, String>,
    managed: BTreeMap<Artifact, Version>,
    dependencies: Vec<Dependency>,
    packaging: String,
}

impl Pom {
    // `other` reads one that this takes something from: its parent, or a list of versions.
    pub(super) fn read(
        xml: &str,
        release: &Release,
        other: &mut dyn FnMut(&Release) -> Result<Pom>,
    ) -> Result<Self> {
        let project = Element::read(xml)?;
        let mut pom = match project.child("parent") {
            Some(parent) => match Self::default().release_of(parent) {
                Some(parent) => other(&parent)?,
                None => bail!("{release} does not say which version its parent has"),
            },
            None => Self::default(),
        };
        pom.packaging = project.text_in("packaging").unwrap_or("jar").into();
        let Release { artifact, version } = release;
        let own = [
            ("groupId", artifact.group.clone()),
            ("artifactId", artifact.name.clone()),
            ("version", version.to_string()),
        ];
        for (name, value) in own {
            pom.properties.insert(format!("project.{name}"), value);
        }
        for property in project
            .child("properties")
            .iter()
            .flat_map(|it| &it.children)
        {
            let value = property.text.trim().to_owned();
            pom.properties.insert(property.name.clone(), value);
        }
        pom.add_managed(&project, other)?;
        pom.add_dependencies(&project);
        Ok(pom)
    }

    fn add_managed(
        &mut self,
        project: &Element,
        other: &mut dyn FnMut(&Release) -> Result<Pom>,
    ) -> Result<()> {
        let managed = project.child("dependencyManagement");
        for dependency in dependencies_in(managed) {
            let Some(release) = self.release_of(dependency) else {
                continue;
            };
            if dependency.text_in("scope") == Some("import") {
                for (artifact, version) in other(&release)?.managed {
                    self.managed.entry(artifact).or_insert(version);
                }
            } else {
                self.managed.insert(release.artifact, release.version);
            }
        }
        Ok(())
    }

    fn add_dependencies(&mut self, project: &Element) {
        for dependency in dependencies_in(Some(project)) {
            let scope = dependency.text_in("scope").unwrap_or("compile");
            let is_optional = dependency.text_in("optional") == Some("true");
            let is_needed = matches!(scope, "compile" | "runtime") && !is_optional;
            if let Some(artifact) = self.artifact_of(dependency).filter(|_| is_needed) {
                let excluded = dependency.child("exclusions");
                let excluded = excluded
                    .iter()
                    .flat_map(|it| it.children_named("exclusion"));
                let excluded = excluded.map(|it| {
                    let part = |name| it.text_in(name).map(|part| self.filled(part));
                    Excluded::new(part("groupId").as_deref(), part("artifactId").as_deref())
                });
                let version = dependency.text_in("version");
                self.dependencies.push(Dependency {
                    version: self.version_of(dependency),
                    range: version.and_then(|version| Range::read(&self.filled(version))),
                    excluded: excluded.collect(),
                    artifact,
                });
            }
        }
    }

    fn artifact_of(&self, element: &Element) -> Option<Artifact> {
        let part = |name| element.text_in(name).map(|part| self.filled(part));
        Some(Artifact::new(part("groupId")?, part("artifactId")?))
    }

    fn version_of(&self, element: &Element) -> Option<Version> {
        Version::read(&self.filled(element.text_in("version")?))
    }

    fn release_of(&self, element: &Element) -> Option<Release> {
        Some(Release {
            artifact: self.artifact_of(element)?,
            version: self.version_of(element)?,
        })
    }

    fn filled(&self, text: &str) -> String {
        let mut filled = text.to_owned();
        for _ in 0..MOST_NESTED {
            let Some((before, rest)) = filled.split_once("${") else {
                break;
            };
            let Some((name, after)) = rest.split_once('}') else {
                break;
            };
            let whole = if name.starts_with("pom.") {
                name.replacen("pom.", "project.", 1)
            } else {
                name.into()
            };
            let Some(value) = self.properties.get(&whole) else {
                break;
            };
            filled = format!("{before}{value}{after}");
        }
        filled
    }

    pub(super) fn needs(&self, release: &Release) -> Needs {
        let with_version = self.dependencies.iter().cloned().map(|mut dependency| {
            if dependency.version.is_none() && dependency.range.is_none() {
                dependency.version = self.managed.get(&dependency.artifact).cloned();
            }
            dependency
        });
        let Release { artifact, version } = release;
        let ending = match self.packaging.as_str() {
            "pom" => None,
            "aar" => Some("aar"),
            _ => Some("jar"),
        };
        let file = ending.map(|ending| format!("{}-{version}.{ending}", artifact.name));
        let is_list = file.is_none() && self.dependencies.is_empty();
        let managed = self.managed.iter().filter(|_| is_list);
        Needs {
            dependencies: with_version.collect(),
            constraints: managed
                .map(|(artifact, version)| Release {
                    artifact: artifact.clone(),
                    version: version.clone(),
                })
                .collect(),
            file,
        }
    }
}

fn dependencies_in(around: Option<&Element>) -> impl Iterator<Item = &Element> {
    let list = around.and_then(|around| around.child("dependencies"));
    list.into_iter()
        .flat_map(|list| list.children_named("dependency"))
}
