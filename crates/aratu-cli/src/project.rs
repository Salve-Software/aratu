//! The package of the app, and what its dependencies add to it.

use std::collections::{BTreeMap, BTreeSet, HashSet};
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
use crate::languages::{Languages, Said};
use crate::launch::{self, Launch};
use crate::output::warn;
use crate::web_links::{self, WebLink};
use crate::widgets::{self, Widget};
use crate::{Platform, background_audio, push, refresh, rough_location, updates};

const FRAMEWORK: &str = "aratu";
const OF_TOOL: &str = env!("CARGO_PKG_VERSION");
const ACTIVITY: &str = "dev.aratu.AratuActivity";
pub(crate) const NAME: &str = "name";

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Settings {
    name: Option<Said>,
    languages: Vec<String>,
    identifier: Option<String>,
    icon: Option<PathBuf>,
    orientation: Orientation,
    launch: launch::Settings,
    links: BTreeSet<String>,
    passwords: BTreeSet<String>,
    opens: BTreeSet<String>,
    background_audio: bool,
    location: LocationAccuracy,
    widgets: Vec<widgets::Settings>,
    updates: Option<updates::Settings>,
    android: AndroidSettings,
    ios: IosSettings,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct AndroidSettings {
    identifier: Option<String>,
    java: Option<PathBuf>,
    resources: Option<PathBuf>,
    permissions: BTreeSet<String>,
    application: Option<PathBuf>,
    activity: Option<String>,
    sdks: Vec<String>,
    repositories: Vec<String>,
    placeholders: BTreeMap<String, String>,
    without: BTreeSet<String>,
    rules: Option<PathBuf>,
    google_services: Option<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct IosSettings {
    identifier: Option<String>,
    framework: Option<String>,
    info: Map<String, Value>,
    objc: Option<PathBuf>,
    privacy: Option<PathBuf>,
    frameworks: Vec<PathBuf>,
    extensions: Vec<PathBuf>,
    files: Vec<PathBuf>,
    entitlements: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Orientation {
    #[default]
    Any,
    Portrait,
    Landscape,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum LocationAccuracy {
    #[default]
    Exact,
    Rough,
}

// Each store takes some that the other refuses.
#[derive(Debug, PartialEq)]
pub(crate) struct Identifiers {
    pub(crate) apple: String,
    pub(crate) android: String,
}

impl Identifiers {
    fn of(settings: &Settings, package: &str) -> Self {
        let own = |identifier: &Option<String>| {
            let identifier = identifier.as_ref().or(settings.identifier.as_ref());
            identifier.map_or_else(|| default_identifier(package), Clone::clone)
        };
        Self {
            apple: own(&settings.ios.identifier),
            android: own(&settings.android.identifier),
        }
    }

    pub(crate) fn check(&self, platform: Platform) -> Result<()> {
        match platform {
            Platform::Android => check_android_identifier(&self.android),
            Platform::Desktop if !cfg!(target_os = "macos") => Ok(()),
            Platform::Desktop | Platform::Ios => check_apple_identifier(&self.apple),
        }
    }
}

// What an app for iPhones has in it that others made, or that is not in Rust.
#[derive(Default)]
pub(crate) struct Embedded {
    pub(crate) frameworks: Vec<PathBuf>,
    pub(crate) extensions: Vec<PathBuf>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) entitlements: Vec<PathBuf>,
}

impl Embedded {
    pub(crate) fn is_empty(&self) -> bool {
        let all = [
            &self.frameworks,
            &self.extensions,
            &self.files,
            &self.entitlements,
        ];
        all.iter().all(|paths| paths.is_empty())
    }

    fn add(&mut self, package: &Path, settings: &IosSettings) {
        let lists = [
            (&mut self.frameworks, &settings.frameworks),
            (&mut self.extensions, &settings.extensions),
            (&mut self.files, &settings.files),
        ];
        for (all, of_package) in lists {
            all.extend(of_package.iter().map(|path| package.join(path)));
        }
        let entitlements = settings.entitlements.iter();
        self.entitlements
            .extend(entitlements.map(|file| package.join(file)));
    }
}

#[derive(Default)]
pub(crate) struct AndroidSdks {
    pub(crate) artifacts: Vec<String>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) repositories: Vec<String>,
    pub(crate) placeholders: BTreeMap<String, String>,
    pub(crate) without: BTreeSet<String>,
    pub(crate) rules: Vec<PathBuf>,
    pub(crate) google_services: Option<PathBuf>,
}

impl AndroidSdks {
    fn add_first(&mut self, package: &Path, settings: &mut AndroidSettings) {
        let is_file = |sdk: &String| [".aar", ".jar"].iter().any(|ending| sdk.ends_with(ending));
        let sdks = settings.sdks.drain(..);
        let (files, mut artifacts): (Vec<_>, Vec<_>) = sdks.partition(is_file);
        artifacts.append(&mut self.artifacts);
        self.artifacts = artifacts;
        let files = files.into_iter().map(|file| package.join(file));
        self.files.splice(0..0, files);
        self.repositories.append(&mut settings.repositories);
        self.placeholders.append(&mut settings.placeholders);
        self.without.append(&mut settings.without);
        let rules = settings.rules.take();
        self.rules.extend(rules.map(|rules| package.join(rules)));
        if let Some(file) = settings.google_services.take() {
            self.google_services = Some(package.join(file));
        }
    }
}

pub(crate) struct Project {
    pub(crate) id: PackageId,
    pub(crate) folder: PathBuf,
    pub(crate) package: String,
    pub(crate) name: String,
    pub(crate) languages: Languages,
    pub(crate) identifiers: Identifiers,
    pub(crate) version: cargo_metadata::semver::Version,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) orientation: Orientation,
    pub(crate) launch: Launch,
    pub(crate) links: BTreeSet<String>,
    pub(crate) web_links: BTreeSet<WebLink>,
    pub(crate) sites_with_passwords: BTreeSet<String>,
    pub(crate) opens: BTreeSet<String>,
    pub(crate) widgets: Vec<Widget>,
    pub(crate) updates: Option<updates::Settings>,
    pub(crate) is_a_library_too: bool,
    pub(crate) target_directory: PathBuf,
    pub(crate) dependencies: BTreeSet<String>,
    pub(crate) sources: Vec<PathBuf>,
    pub(crate) own_crates: BTreeSet<String>,
    pub(crate) folders_of_packages: BTreeSet<PathBuf>,
    pub(crate) java: Vec<PathBuf>,
    pub(crate) resources: Vec<PathBuf>,
    pub(crate) permissions: BTreeSet<String>,
    pub(crate) application_elements: String,
    pub(crate) activity: String,
    pub(crate) android_sdks: AndroidSdks,
    pub(crate) framework: String,
    pub(crate) framework_version: String,
    pub(crate) framework_sources: Vec<PathBuf>,
    pub(crate) objc: Vec<PathBuf>,
    pub(crate) ios_info: Map<String, Value>,
    pub(crate) privacy: Vec<PathBuf>,
    pub(crate) embedded: Embedded,
}

impl Project {
    pub(crate) fn load(package: Option<&str>) -> Result<Self> {
        let metadata = MetadataCommand::new().exec()?;
        if let Some(advice) = version_in(&metadata).and_then(|of_app| fit(&of_app, OF_TOOL)) {
            warn("Versions", advice);
        }
        let app = match package {
            Some(name) => find_member(&metadata, name)?,
            None => current_app(&metadata)?,
        };
        let settings = settings_of(app)?;
        let (links, web_links) = web_links::split(settings.links.clone())?;
        let mut languages = Languages::new(settings.languages.clone())?;
        let name = (settings.name.clone()).unwrap_or_else(|| title_of(&app.name).into());
        let mut project = Self {
            id: app.id.clone(),
            folder: directory_of(app).to_owned(),
            package: app.name.to_string(),
            identifiers: Identifiers::of(&settings, &app.name),
            name: languages.add(NAME, name)?,
            languages,
            version: app.version.clone(),
            icon: settings.icon.map(|icon| directory_of(app).join(icon)),
            orientation: settings.orientation,
            launch: Launch::default(),
            links,
            web_links,
            sites_with_passwords: web_links::sites_of_passwords(settings.passwords.clone())?,
            opens: BTreeSet::new(),
            widgets: Vec::new(),
            updates: settings.updates,
            is_a_library_too: app.targets.iter().any(Target::is_cdylib),
            target_directory: metadata.target_directory.clone().into(),
            dependencies: BTreeSet::new(),
            sources: Vec::new(),
            own_crates: BTreeSet::new(),
            framework_sources: Vec::new(),
            folders_of_packages: BTreeSet::new(),
            java: Vec::new(),
            resources: Vec::new(),
            permissions: BTreeSet::new(),
            application_elements: String::new(),
            activity: (settings.android.activity).unwrap_or_else(|| ACTIVITY.into()),
            android_sdks: AndroidSdks::default(),
            framework: (settings.ios.framework).unwrap_or_else(|| module_of(&app.name)),
            framework_version: precise_version_in(&metadata).unwrap_or_default(),
            objc: Vec::new(),
            ios_info: Map::new(),
            privacy: Vec::new(),
            embedded: Embedded::default(),
        };
        let used = used_by(&app.name)?;
        for package in with_dependencies(&metadata, app).into_iter().rev() {
            if used.contains(&(package.name.to_string(), format!("v{}", package.version))) {
                project.add(package)?;
            }
        }
        if settings.background_audio {
            background_audio::allow(&mut project)?;
        }
        if settings.location == LocationAccuracy::Rough {
            rough_location::ask_for_no_more(&mut project)?;
        }
        push::allow(&mut project);
        refresh::allow(&mut project);
        let (languages, used) = (&mut project.languages, &project.dependencies);
        project.widgets = widgets::of(settings.widgets, languages, |name| used.contains(name))?;
        project.languages.add_all(&mut project.ios_info)?;
        project.launch = Launch::new(settings.launch, directory_of(app), &project.dependencies);
        Ok(project)
    }

    fn add(&mut self, package: &Package) -> Result<()> {
        let directory = directory_of(package);
        let mut settings = settings_of(package)?;
        self.embedded.add(directory, &settings.ios);
        self.android_sdks
            .add_first(directory, &mut settings.android);
        self.dependencies.insert(package.name.to_string());
        self.folders_of_packages
            .extend(directory.parent().map(Into::into));
        self.opens.extend(settings.opens);
        self.permissions.extend(settings.android.permissions);
        self.ios_info.extend(settings.ios.info);
        let privacy = settings.ios.privacy.map(|file| directory.join(file));
        self.privacy.extend(privacy);
        let objc = settings.ios.objc.map(|objc| directory.join(objc));
        self.objc.extend(objc);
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
            if is_of_framework(&package.name) {
                self.framework_sources.push(directory.to_owned());
            } else {
                let targets = package.targets.iter();
                let names = targets.filter(|target| target.is_lib() || target.is_bin());
                let names = names.map(|target| target.name.replace('-', "_"));
                self.own_crates.extend(names);
            }
        }
        Ok(())
    }

    pub(crate) fn library(&self) -> String {
        self.package.replace('-', "_")
    }

    pub(crate) fn library_directory(&self) -> PathBuf {
        self.target_directory.join("library")
    }

    pub(crate) fn build_number(&self) -> u64 {
        let version = &self.version;
        version.major * 1_000_000 + version.minor * 1_000 + version.patch
    }

    // What the files of a bundle say of the app.
    pub(crate) fn stamp(&self) -> String {
        format!("{} {}", self.identifiers.apple, self.version)
    }

    // Not the usual directory, so that these builds do not wait for those of an editor.
    pub(crate) fn development_directory(&self) -> PathBuf {
        self.target_directory.join("aratu")
    }
}

fn version_in(metadata: &Metadata) -> Option<String> {
    let mut packages = metadata.packages.iter();
    let framework = packages.find(|package| package.name == FRAMEWORK)?;
    Some(framework.version.to_string())
}

// With the commit, if it comes from a repository.
fn precise_version_in(metadata: &Metadata) -> Option<String> {
    let version = version_in(metadata)?;
    let mut packages = metadata.packages.iter();
    let source = packages
        .find(|package| package.name == FRAMEWORK)?
        .source
        .as_ref();
    let commit = source.and_then(|source| source.repr.split_once('#'));
    Some(commit.map_or_else(
        || version.clone(),
        |(_, commit)| format!("{version} ({commit})"),
    ))
}

fn is_of_framework(package: &str) -> bool {
    let rest = package.strip_prefix(FRAMEWORK);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

// The tool and the framework speak to each other, and are only tried in the same version.
fn fit(of_app: &str, of_tool: &str) -> Option<String> {
    (of_app != of_tool).then(|| {
        format!(
            "the app has Aratu {of_app}, and this tool is {of_tool}: name the tag `v{of_tool}` in \
             `Cargo.toml`, or install the tool of {of_app}"
        )
    })
}

fn directory_of(package: &Package) -> &Path {
    let parent = package.manifest_path.parent();
    parent.expect("a manifest is in a directory").as_std_path()
}

fn settings_of(package: &Package) -> Result<Settings> {
    match package.metadata.get("aratu") {
        Some(settings) => {
            read_settings(settings).with_context(|| package.manifest_path.to_string())
        }
        None => Ok(Settings::default()),
    }
}

fn read_settings(settings: &Value) -> Result<Settings> {
    let table = "[package.metadata.aratu]";
    let read = serde_json::from_value(settings.clone());
    read.with_context(|| match misplaced_in(settings) {
        Some((name, phone)) => {
            format!("`{name}` goes in `[package.metadata.aratu.{phone}]`, and not in `{table}`")
        }
        None => table.to_owned(),
    })
}

fn misplaced_in(settings: &Value) -> Option<(&String, &'static str)> {
    settings.as_object()?.iter().find_map(|(name, value)| {
        let alone = Value::from_iter([(name.clone(), value.clone())]);
        if serde_json::from_value::<Settings>(alone.clone()).is_ok() {
            None
        } else if serde_json::from_value::<AndroidSettings>(alone.clone()).is_ok() {
            Some((name, "android"))
        } else {
            let is_of_ios = serde_json::from_value::<IosSettings>(alone).is_ok();
            is_of_ios.then_some((name, "ios"))
        }
    })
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
        [] => bail!(
            "no app here: it has `src/lib.rs`, with `aratu::main!(run);` and `pub fn run()`, \
             `src/main.rs`, which calls `run`, and `{FRAMEWORK}` in its `[dependencies]`"
        ),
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
    tree.args(["--color", "never"]);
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

fn module_of(package: &str) -> String {
    title_of(package).replace(' ', "")
}

pub(crate) fn default_identifier(package: &str) -> String {
    let name: String = package
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    format!("com.example.{name}")
}

fn has_words(identifier: &str, and: char) -> bool {
    let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || letter == and;
    let mut words = identifier.split('.');
    words.all(|word| !word.is_empty() && word.chars().all(is_allowed))
}

fn check_apple_identifier(identifier: &str) -> Result<()> {
    if has_words(identifier, '-') {
        return Ok(());
    }
    bail!(
        "invalid identifier {identifier:?} for Apple's systems: it has letters, digits and dashes, \
         in words with dots between them. Another one for them goes in \
         [package.metadata.aratu.ios]"
    )
}

fn check_android_identifier(identifier: &str) -> Result<()> {
    let starts_with_letter = |word: &str| word.starts_with(|first: char| first.is_alphabetic());
    let is_long = identifier.contains('.') && identifier.split('.').all(starts_with_letter);
    if is_long && has_words(identifier, '_') {
        return Ok(());
    }
    bail!(
        "invalid identifier {identifier:?} for Android: it has letters, digits and underscores, in \
         two or more words with dots between them, and each word starts with a letter. Another one \
         for it goes in [package.metadata.aratu.android]"
    )
}

pub(crate) fn check_identifier_for_both(identifier: &str) -> Result<()> {
    check_android_identifier(identifier)?;
    check_apple_identifier(identifier)
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_setting_of_one_phone_is_told_its_table() {
        let told = |settings: Value| match read_settings(&settings) {
            Ok(_) => String::new(),
            Err(error) => error.to_string(),
        };
        let android =
            told(json!({"name": "Notes", "permissions": ["android.permission.INTERNET"]}));
        assert!(android.starts_with("`permissions` goes in `[package.metadata.aratu.android]`"));
        let ios = told(json!({"info": {"UIFileSharingEnabled": true}}));
        assert!(ios.starts_with("`info` goes in `[package.metadata.aratu.ios]`"));
        assert_eq!(told(json!({"nam": "Notes"})), "[package.metadata.aratu]");
        assert_eq!(told(json!({"name": "Notes"})), "");
    }

    pub(crate) fn project(package: &str) -> Project {
        Project {
            id: PackageId {
                repr: package.into(),
            },
            folder: PathBuf::new(),
            package: package.into(),
            name: title_of(package),
            languages: Languages::default(),
            identifiers: Identifiers::of(&Settings::default(), package),
            version: cargo_metadata::semver::Version::new(1, 2, 3),
            icon: None,
            orientation: Orientation::Any,
            launch: Launch::default(),
            links: BTreeSet::new(),
            web_links: BTreeSet::new(),
            sites_with_passwords: BTreeSet::new(),
            opens: BTreeSet::new(),
            widgets: Vec::new(),
            updates: None,
            is_a_library_too: false,
            target_directory: "target".into(),
            dependencies: BTreeSet::new(),
            sources: Vec::new(),
            own_crates: BTreeSet::new(),
            framework_sources: Vec::new(),
            folders_of_packages: BTreeSet::new(),
            java: Vec::new(),
            resources: Vec::new(),
            permissions: BTreeSet::new(),
            application_elements: String::new(),
            activity: ACTIVITY.into(),
            android_sdks: AndroidSdks::default(),
            framework: module_of(package),
            framework_version: OF_TOOL.into(),
            objc: Vec::new(),
            ios_info: Map::new(),
            privacy: Vec::new(),
            embedded: Embedded::default(),
        }
    }

    #[test]
    fn a_package_has_a_title_and_an_identifier() {
        assert_eq!(title_of("shopping-list"), "Shopping List");
        assert_eq!(module_of("shopping-list"), "ShoppingList");
        assert_eq!(title_of("água_viva"), "Água Viva");
        assert_eq!(
            default_identifier("shopping-list"),
            "com.example.shoppinglist"
        );
    }

    #[test]
    fn each_store_takes_its_own_identifiers() {
        let cases = [
            ("com.example.notes", true, true),
            ("br.com.Loja2", true, true),
            ("com.example.my-app", true, false),
            ("com.example.my_app", false, true),
            ("com.2go", true, false),
            ("notes", true, false),
            ("com..a", false, false),
            ("com.example.água", false, false),
            ("", false, false),
        ];
        for (identifier, on_apple, on_android) in cases {
            let both = [Platform::Ios, Platform::Android].map(|platform| {
                let settings = Settings {
                    identifier: Some(identifier.into()),
                    ..Settings::default()
                };
                let own = Identifiers::of(&settings, "notes");
                own.check(platform).is_ok()
            });
            assert_eq!(both, [on_apple, on_android], "{identifier:?}");
            let is_new = check_identifier_for_both(identifier).is_ok();
            assert_eq!(is_new, on_apple && on_android, "{identifier:?}");
        }
    }

    #[test]
    fn an_app_may_have_another_identifier_in_each_store() {
        let settings = |settings| serde_json::from_value::<Settings>(settings).expect("valid");
        let both = settings(serde_json::json!({
            "identifier": "com.example.notes",
            "ios": { "identifier": "com.example.my-notes" },
            "android": { "identifier": "com.example.my_notes" },
        }));
        let wanted = Identifiers {
            apple: "com.example.my-notes".into(),
            android: "com.example.my_notes".into(),
        };
        assert_eq!(Identifiers::of(&both, "notes"), wanted);
        let one = settings(serde_json::json!({ "ios": { "identifier": "com.example.my-notes" } }));
        let wanted = Identifiers {
            android: "com.example.notes".into(),
            ..wanted
        };
        assert_eq!(Identifiers::of(&one, "notes"), wanted);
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
    fn a_tool_of_another_version_is_told() {
        assert_eq!(fit("0.1.0", "0.1.0"), None);
        let advice = fit("0.1.0", "0.2.0-beta.1").expect("they are not the same");
        assert!(advice.contains("the tag `v0.2.0-beta.1`"), "{advice}");
        assert!(advice.contains("the tool of 0.1.0"), "{advice}");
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
