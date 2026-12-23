//! The package of the app, and what its dependencies add to it.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use anyhow::{Context, Result, bail};
use cargo_metadata::{
    DependencyKind, Metadata, MetadataCommand, Package, PackageId, Target, TargetKind,
};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::command::run;

const FRAMEWORK: &str = "aratu";

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Settings {
    name: Option<String>,
    identifier: Option<String>,
    icon: Option<PathBuf>,
    links: BTreeSet<String>,
    android: AndroidSettings,
    ios: IosSettings,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct AndroidSettings {
    java: Option<PathBuf>,
    resources: Option<PathBuf>,
    permissions: BTreeSet<String>,
    application: Option<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct IosSettings {
    info: Map<String, Value>,
}

pub(crate) struct Project {
    pub(crate) id: PackageId,
    pub(crate) package: String,
    pub(crate) name: String,
    pub(crate) identifier: String,
    pub(crate) version: cargo_metadata::semver::Version,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) links: BTreeSet<String>,
    pub(crate) target_directory: PathBuf,
    pub(crate) dependencies: BTreeSet<String>,
    pub(crate) sources: Vec<PathBuf>,
    pub(crate) java: Vec<PathBuf>,
    pub(crate) resources: Vec<PathBuf>,
    pub(crate) permissions: BTreeSet<String>,
    pub(crate) application_elements: String,
    pub(crate) ios_info: Map<String, Value>,
}

impl Project {
    pub(crate) fn load(package: Option<&str>) -> Result<Self> {
        let metadata = MetadataCommand::new().exec()?;
        let app = match package {
            Some(name) => find_member(&metadata, name)?,
            None => current_app(&metadata)?,
        };
        let settings = settings_of(app)?;
        let mut project = Self {
            id: app.id.clone(),
            package: app.name.to_string(),
            name: settings.name.unwrap_or_else(|| title_of(&app.name)),
            identifier: settings
                .identifier
                .unwrap_or_else(|| default_identifier(&app.name)),
            version: app.version.clone(),
            icon: settings.icon.map(|icon| directory_of(app).join(icon)),
            links: settings.links,
            target_directory: metadata.target_directory.clone().into(),
            dependencies: BTreeSet::new(),
            sources: Vec::new(),
            java: Vec::new(),
            resources: Vec::new(),
            permissions: BTreeSet::new(),
            application_elements: String::new(),
            ios_info: Map::new(),
        };
        check_identifier(&project.identifier)?;
        let used = used_by(&app.name)?;
        for package in with_dependencies(&metadata, app).into_iter().rev() {
            if used.contains(&(package.name.to_string(), format!("v{}", package.version))) {
                project.add(package)?;
            }
        }
        Ok(project)
    }

    fn add(&mut self, package: &Package) -> Result<()> {
        let directory = directory_of(package);
        let settings = settings_of(package)?;
        self.dependencies.insert(package.name.to_string());
        self.permissions.extend(settings.android.permissions);
        self.ios_info.extend(settings.ios.info);
        let java = settings.android.java.map(|java| directory.join(java));
        self.java.extend(java);
        let resources = settings.android.resources;
        self.resources
            .extend(resources.map(|resources| directory.join(resources)));
        if let Some(file) = settings.android.application {
            let file = directory.join(file);
            let elements = fs::read_to_string(&file);
            let elements = elements.with_context(|| file.display().to_string())?;
            self.application_elements.push_str(&elements);
        }
        if package.source.is_none() {
            self.sources.push(directory.to_owned());
        }
        Ok(())
    }

    pub(crate) fn library(&self) -> String {
        self.package.replace('-', "_")
    }

    pub(crate) fn build_number(&self) -> u64 {
        let version = &self.version;
        version.major * 1_000_000 + version.minor * 1_000 + version.patch
    }

    // Not the usual directory, so that these builds do not wait for those of an editor.
    pub(crate) fn development_directory(&self) -> PathBuf {
        self.target_directory.join("aratu")
    }
}

fn directory_of(package: &Package) -> &Path {
    let parent = package.manifest_path.parent();
    parent.expect("a manifest is in a directory").as_std_path()
}

fn settings_of(package: &Package) -> Result<Settings> {
    match package.metadata.get("aratu") {
        Some(settings) => serde_json::from_value(settings.clone())
            .with_context(|| format!("[package.metadata.aratu] of {}", package.manifest_path)),
        None => Ok(Settings::default()),
    }
}

fn is_app(package: &Package) -> bool {
    let depends_on_framework = package.dependencies.iter().any(|dependency| {
        dependency.name == FRAMEWORK && dependency.kind == DependencyKind::Normal
    });
    let has = |kind: TargetKind| {
        package
            .targets
            .iter()
            .any(|target| target.kind.contains(&kind))
    };
    depends_on_framework && has(TargetKind::Bin) && package.targets.iter().any(Target::is_lib)
}

fn find_member<'a>(metadata: &'a Metadata, name: &str) -> Result<&'a Package> {
    let members = metadata.workspace_packages();
    let member = members.into_iter().find(|package| package.name == name);
    member.with_context(|| format!("no package named {name:?} in the workspace"))
}

fn current_app(metadata: &Metadata) -> Result<&Package> {
    let here = env::current_dir()?;
    let members = metadata.workspace_packages();
    let around = members
        .iter()
        .filter(|package| here.starts_with(directory_of(package)));
    let nearest = around.max_by_key(|package| directory_of(package).components().count());
    if let Some(package) = nearest.filter(|package| is_app(package)) {
        return Ok(package);
    }
    let apps: Vec<_> = members
        .into_iter()
        .filter(|package| is_app(package))
        .collect();
    match apps[..] {
        [app] => Ok(app),
        [] => bail!("no app here: it needs a library, a binary and the `{FRAMEWORK}` dependency"),
        _ => {
            let names: Vec<_> = apps.iter().map(|app| app.name.as_str()).collect();
            bail!("choose an app with --package: {}", names.join(", "))
        }
    }
}

// The metadata has the features that any app of the workspace asks for, and one app may use fewer.
fn used_by(package: &str) -> Result<HashSet<(String, String)>> {
    let mut tree = Command::new("cargo");
    tree.args(["tree", "--package", package, "--edges", "normal"]);
    tree.args(["--target", "all", "--prefix", "none", "--format", "{p}"]);
    Ok(packages_in(&run(&mut tree)?))
}

fn packages_in(tree: &str) -> HashSet<(String, String)> {
    let package = |line: &str| {
        let mut words = line.split_whitespace();
        Some((words.next()?.to_owned(), words.next()?.to_owned()))
    };
    tree.lines().filter_map(package).collect()
}

fn with_dependencies<'a>(metadata: &'a Metadata, app: &'a Package) -> Vec<&'a Package> {
    let nodes = metadata.resolve.iter().flat_map(|resolve| &resolve.nodes);
    let nodes: std::collections::HashMap<_, _> = nodes.map(|node| (&node.id, node)).collect();
    let mut seen = HashSet::from([&app.id]);
    let mut pending = vec![&app.id];
    let mut packages = Vec::new();
    while let Some(id) = pending.pop() {
        packages.push(&metadata[id]);
        let dependencies = nodes.get(id).into_iter().flat_map(|node| &node.deps);
        for dependency in dependencies {
            let is_normal =
                |kind: &cargo_metadata::DepKindInfo| kind.kind == DependencyKind::Normal;
            if dependency.dep_kinds.iter().any(is_normal) && seen.insert(&dependency.pkg) {
                pending.push(&dependency.pkg);
            }
        }
    }
    packages
}

pub(crate) fn title_of(package: &str) -> String {
    let words = package.split(['-', '_']).filter(|word| !word.is_empty());
    let capitalized = words.map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    capitalized.collect::<Vec<_>>().join(" ")
}

pub(crate) fn default_identifier(package: &str) -> String {
    let name: String = package
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    format!("com.example.{name}")
}

// Android refuses dashes and iOS refuses underscores, so neither is allowed.
pub(crate) fn check_identifier(identifier: &str) -> Result<()> {
    let is_word = |word: &str| {
        word.starts_with(|first: char| first.is_ascii_alphabetic())
            && word.chars().all(|letter| letter.is_ascii_alphanumeric())
    };
    if identifier.contains('.') && identifier.split('.').all(is_word) {
        return Ok(());
    }
    bail!(
        "invalid identifier {identifier:?}: it is two or more words of letters and digits with \
         dots between them, like com.example.notes"
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn project(package: &str) -> Project {
        Project {
            id: PackageId {
                repr: package.into(),
            },
            package: package.into(),
            name: title_of(package),
            identifier: default_identifier(package),
            version: cargo_metadata::semver::Version::new(1, 2, 3),
            icon: None,
            links: BTreeSet::new(),
            target_directory: "target".into(),
            dependencies: BTreeSet::new(),
            sources: Vec::new(),
            java: Vec::new(),
            resources: Vec::new(),
            permissions: BTreeSet::new(),
            application_elements: String::new(),
            ios_info: Map::new(),
        }
    }

    #[test]
    fn a_package_has_a_title_and_an_identifier() {
        assert_eq!(title_of("shopping-list"), "Shopping List");
        assert_eq!(title_of("água_viva"), "Água Viva");
        assert_eq!(
            default_identifier("shopping-list"),
            "com.example.shoppinglist"
        );
    }

    #[test]
    fn an_identifier_is_valid_in_both_stores() {
        for valid in ["com.example.notes", "br.com.Loja2"] {
            assert!(check_identifier(valid).is_ok(), "{valid}");
        }
        for invalid in [
            "notes",
            "com.example.my-app",
            "com.example.my_app",
            "com..a",
            "com.2go",
            "",
        ] {
            assert!(check_identifier(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn a_package_that_the_tree_repeats_is_used_once() {
        let tree = "mail v0.0.1 (/home/me/mail)\n\naratu v0.0.1 (/home/me/aratu)\n\
            serde v1.0.230\naratu v0.0.1 (/home/me/aratu) (*)\n";
        let used = packages_in(tree);
        assert_eq!(used.len(), 3);
        assert!(used.contains(&("serde".into(), "v1.0.230".into())));
    }

    #[test]
    fn unknown_settings_are_an_error() {
        let settings = serde_json::json!({ "identifer": "com.example.notes" });
        assert!(serde_json::from_value::<Settings>(settings).is_err());
        let settings = serde_json::json!({
            "identifier": "com.example.notes",
            "android": { "permissions": ["android.permission.CAMERA"] },
            "ios": { "info": { "NSCameraUsageDescription": "To scan a code" } },
        });
        let settings: Settings = serde_json::from_value(settings).expect("valid settings");
        assert_eq!(settings.android.permissions.len(), 1);
        assert_eq!(settings.ios.info.len(), 1);
    }
}
