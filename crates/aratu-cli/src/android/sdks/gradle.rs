//! The metadata of Gradle: <https://github.com/gradle/gradle/blob/master/platforms/documentation/docs/src/docs/design/gradle-module-metadata-latest-specification.md>

use std::cmp::Reverse;
use std::collections::BTreeMap;

use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;

use super::metadata::{Artifact, Dependency, Excluded, Needs, Release};
use super::version::{Range, Version};

#[derive(Deserialize)]
struct Module {
    variants: Vec<Variant>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Variant {
    #[serde(default)]
    attributes: BTreeMap<String, Value>,
    #[serde(rename = "available-at")]
    available_at: Option<Place>,
    #[serde(default)]
    dependencies: Vec<Needed>,
    #[serde(default)]
    dependency_constraints: Vec<Needed>,
    #[serde(default)]
    files: Vec<OfFile>,
}

#[derive(Deserialize)]
struct Place {
    group: String,
    module: String,
    version: String,
}

#[derive(Deserialize)]
struct Needed {
    group: String,
    module: String,
    #[serde(default)]
    version: Wanted,
    #[serde(default)]
    excludes: Vec<Named>,
}

#[derive(Default, Deserialize)]
struct Wanted {
    strictly: Option<String>,
    requires: Option<String>,
    prefers: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    group: Option<String>,
    module: Option<String>,
}

#[derive(Deserialize)]
struct OfFile {
    url: String,
}

pub(super) fn read(json: &str) -> Result<Option<Needs>> {
    let module: Module = serde_json::from_str(json)?;
    let to_run = module.variants.into_iter().filter(Variant::is_to_run);
    let best = to_run.min_by_key(|variant| Reverse(variant.fitness()));
    Ok(best.map(Variant::into_needs))
}

impl Variant {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.get(name)?.as_str()
    }

    fn is_to_run(&self) -> bool {
        let kind = self.attribute("org.gradle.category");
        let is_code = matches!(kind, None | Some("library" | "platform"));
        is_code && matches!(self.usage(), None | Some("java-runtime"))
    }

    fn usage(&self) -> Option<&str> {
        self.attribute("org.gradle.usage")
    }

    // The same module may be there for a phone and for a server, and in a build for its makers.
    fn fitness(&self) -> [u8; 4] {
        let surroundings = match self.attribute("org.gradle.jvm.environment") {
            Some("android") => 2,
            None => 1,
            Some(_) => 0,
        };
        let is_of_android =
            self.attribute("org.jetbrains.kotlin.platform.type") == Some("androidJvm");
        let build = self.attribute("com.android.build.api.attributes.BuildTypeAttr");
        [
            self.usage().is_some().into(),
            surroundings,
            is_of_android.into(),
            (build != Some("debug")).into(),
        ]
    }

    fn into_needs(self) -> Needs {
        if let Some(place) = self.available_at {
            let elsewhere = Dependency {
                version: Version::read(&place.version),
                range: None,
                artifact: Artifact::new(place.group, place.module),
                excluded: [].into(),
            };
            return Needs {
                dependencies: vec![elsewhere],
                ..Needs::default()
            };
        }
        let constraints = self.dependency_constraints.into_iter();
        let file = self.files.into_iter().next();
        Needs {
            dependencies: self.dependencies.into_iter().map(Needed::into).collect(),
            constraints: constraints.filter_map(Needed::into_release).collect(),
            file: file.map(|file| file.url),
        }
    }
}

impl Needed {
    fn into_release(self) -> Option<Release> {
        let Dependency {
            artifact, version, ..
        } = self.into();
        version.map(|version| Release { artifact, version })
    }
}

impl From<Needed> for Dependency {
    fn from(needed: Needed) -> Self {
        let Wanted {
            strictly,
            requires,
            prefers,
        } = needed.version;
        let tried_by_its_maker = prefers.as_deref().and_then(Version::read);
        let wanted = strictly.or(requires).unwrap_or_default();
        let version = Version::read(&wanted).or(tried_by_its_maker);
        let excluded = needed.excludes.iter();
        Self {
            artifact: Artifact::new(needed.group, needed.module),
            range: Range::read(&wanted).filter(|_| version.is_none()),
            version,
            excluded: excluded
                .map(|it| Excluded::new(it.group.as_deref(), it.module.as_deref()))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(variants: &str) -> Needs {
        let json = format!("{{\"formatVersion\": \"1.1\", \"variants\": [{variants}]}}");
        read(&json).expect("a module").expect("something to run")
    }

    #[test]
    fn a_phone_gets_what_is_made_for_it() {
        let variant = |platform: &str, usage: &str, module: &str| {
            format!(
                r#"{{"name": "x", "attributes": {{"org.gradle.category": "library", "org.gradle.usage": "{usage}",
                "org.gradle.jvm.version": 8, "org.jetbrains.kotlin.platform.type": "{platform}"}},
                "available-at": {{"url": "x", "group": "com.example", "module": "{module}", "version": "1.2"}}}}"#
            )
        };
        let variants = [
            variant("common", "kotlin-metadata", "tides-common"),
            variant("jvm", "java-runtime", "tides-jvm"),
            variant("androidJvm", "java-api", "tides-to-compile"),
            variant("androidJvm", "java-runtime", "tides-android"),
        ];
        let needs = needs(&variants.join(","));
        let elsewhere = Dependency::parse("com.example:tides-android:1.2").expect("an artifact");
        assert_eq!((needs.dependencies, needs.file), (vec![elsewhere], None));
    }

    #[test]
    fn a_variant_tells_its_file_and_what_it_needs() {
        let needs = needs(
            r#"{"name": "release", "attributes": {"org.gradle.usage": "java-runtime"},
            "dependencies": [
                {"group": "a", "module": "b", "version": {"requires": "1.0"}, "excludes": [{"group": "c", "module": "*"}]},
                {"group": "a", "module": "d", "version": {"strictly": "2.0", "requires": "1.0"}},
                {"group": "a", "module": "g", "version": {"requires": "[1.0,2.0)", "prefers": "1.5"}},
                {"group": "a", "module": "e"}],
            "dependencyConstraints": [{"group": "a", "module": "f", "version": {"requires": "3.0"}}],
            "files": [{"name": "x-release.aar", "url": "x-1.0.aar", "size": 1, "sha256": "ab"}]}"#,
        );
        let versions = needs
            .dependencies
            .iter()
            .map(|it| it.version.as_ref().map(ToString::to_string));
        let expected = [Some("1.0"), Some("2.0"), Some("1.5"), None];
        assert_eq!(
            versions.collect::<Vec<_>>(),
            expected.map(|it| it.map(String::from))
        );
        let excluded = needs.dependencies[0].excluded.first().expect("one");
        assert!(
            excluded.is(&Artifact::new("c", "any")) && !excluded.is(&Artifact::new("a", "any"))
        );
        assert_eq!(needs.constraints[0].to_string(), "a:f:3.0");
        assert_eq!(needs.file.as_deref(), Some("x-1.0.aar"));
    }

    #[test]
    fn a_module_that_only_leads_on_says_no_usage() {
        let needs = needs(
            r#"{"name": "common", "attributes": {"org.gradle.category": "library"},
            "dependencies": [{"group": "a", "module": "b", "version": {"requires": "[1.0,2.0)"}}]}"#,
        );
        assert_eq!((needs.file, &needs.dependencies[0].version), (None, &None));
        assert_eq!(needs.dependencies[0].range, Range::read("[1.0,2.0)"));
    }

    #[test]
    fn a_module_with_nothing_to_run_leaves_it_to_the_pom() {
        let json =
            r#"{"variants": [{"name": "x", "attributes": {"org.gradle.usage": "java-api"}}]}"#;
        assert_eq!(read(json).expect("a module"), None);
    }
}
