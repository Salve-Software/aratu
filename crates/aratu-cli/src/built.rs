//! Gives a new project the crates that the last one built, so that only the first project waits for
//! them. Cargo looks at each one, and builds again what does not fit.

use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, io, iter};

use cargo_metadata::{Dependency, Metadata, MetadataCommand, Package};

use crate::command::run;

const FRAMEWORK: &str = "aratu";
const PROFILE: &str = "debug";
const FOLDERS: [&str; 3] = ["deps", "build", ".fingerprint"];
const LOCKS: [&str; 2] = [".cargo-lock", ".cargo-build-lock"];
const DIGITS_OF_HASH: usize = 16;
const MOST_REMEMBERED: usize = 10;
const NOT_FOR_TIME_MACHINE: &str = "com.apple.metadata:com_apple_backup_excludeItem";

pub(crate) struct Projects {
    list: PathBuf,
}

struct Workspace {
    root: PathBuf,
    target: PathBuf,
    framework: Option<Dependency>,
    own_crates: HashSet<String>,
}

impl Projects {
    pub(crate) fn of_the_user() -> Option<Self> {
        let cargo = env::var_os("CARGO_HOME").map(PathBuf::from);
        let cargo = cargo.or_else(|| Some(env::home_dir()?.join(".cargo")))?;
        let list = cargo.join("aratu/projects");
        Some(Self { list })
    }

    pub(crate) fn remember(&self, project: &Path) -> io::Result<()> {
        let others = self.others(project);
        let projects = iter::once(project.to_owned()).chain(others);
        let lines = projects.map(|path| format!("{}\n", path.display()));
        fs::create_dir_all(self.list.parent().unwrap_or(Path::new(".")))?;
        fs::write(&self.list, lines.take(MOST_REMEMBERED).collect::<String>())
    }

    pub(crate) fn copy_crates_to(&self, project: &Path) -> Option<PathBuf> {
        let new = Workspace::at(project)?;
        let mut others = self.others(project).into_iter();
        others.find(|other| {
            let other = Workspace::at(other);
            other.is_some_and(|other| other.copy_crates_to(&new).unwrap_or(false))
        })
    }

    fn others(&self, project: &Path) -> Vec<PathBuf> {
        let list = fs::read_to_string(&self.list).unwrap_or_default();
        let paths = list.lines().map(PathBuf::from);
        paths.filter(|other| other != project).collect()
    }
}

impl Workspace {
    fn at(project: &Path) -> Option<Self> {
        let metadata = metadata_of(project)?;
        let root = PathBuf::from(metadata.workspace_root);
        let packages = with_crates_that_are_no_members(&root, metadata.packages);
        let targets = packages.iter().flat_map(|own| &own.targets);
        let targets = targets.map(|target| target.name.clone());
        let names = packages.iter().map(|own| own.name.to_string());
        let mut dependencies = packages.iter().flat_map(|own| &own.dependencies);
        let framework = dependencies.find(|used| used.name == FRAMEWORK);
        Some(Self {
            framework: framework.cloned(),
            own_crates: targets
                .chain(names)
                .map(|name| name.replace('-', "_"))
                .collect(),
            target: metadata.target_directory.into(),
            root,
        })
    }

    fn has_the_framework_of(&self, other: &Self) -> bool {
        let (Some(own), Some(others)) = (&self.framework, &other.framework) else {
            return false;
        };
        own.path == others.path && own.source == others.source && own.req == others.req
    }

    fn copy_crates_to(&self, new: &Self) -> io::Result<bool> {
        let lock = new.root.join("Cargo.lock");
        if !self.has_the_framework_of(new) || new.target.exists() || lock.exists() {
            return Ok(false);
        }
        let mut is_copied = false;
        for profile in development_folders_in(&self.target) {
            is_copied |= self.copy_profile(&profile, new)?;
        }
        if is_copied {
            fs::copy(self.root.join("Cargo.lock"), lock)?;
            leave_out_of_backups(&self.target, &new.target);
        }
        Ok(is_copied)
    }

    fn copy_profile(&self, profile: &Path, new: &Self) -> io::Result<bool> {
        let [from, to] = [self, new].map(|workspace| workspace.target.join(profile));
        let locks = LOCKS.iter().map(|name| File::open(from.join(name)));
        let locks: Vec<File> = locks.flatten().collect();
        if locks.iter().any(|lock| lock.try_lock_shared().is_err()) {
            return Ok(false);
        }
        for folder in FOLDERS {
            fs::create_dir_all(to.join(folder))?;
            for name in names_in(&from.join(folder)) {
                if !self.is_own(&name.to_string_lossy()) {
                    let place = Path::new(folder).join(name);
                    copy(&from.join(&place), &to.join(&place))?;
                }
            }
        }
        Ok(true)
    }

    // Two projects may have a crate of one name, and cargo tells them apart only by their dates. Each unit
    // of a crate has a hash in its name, and since Rust 1.100 a folder in that of the crate.
    fn is_own(&self, file: &str) -> bool {
        let unit = file.split('.').next().unwrap_or(file);
        let is_hash = |end: &str| end.len() == DIGITS_OF_HASH;
        let name = match unit.rsplit_once('-') {
            Some((name, end)) if is_hash(end) => name,
            _ => unit,
        };
        let name = name.replace('-', "_");
        let library = name.strip_prefix("lib").unwrap_or(&name);
        self.own_crates.contains(&name) || self.own_crates.contains(library)
    }
}

fn metadata_of(folder: &Path) -> Option<Metadata> {
    let mut command = MetadataCommand::new();
    command.current_dir(folder).no_deps().exec().ok()
}

fn with_crates_that_are_no_members(root: &Path, mut packages: Vec<Package>) -> Vec<Package> {
    let mut next = 0;
    while let Some(package) = packages.get(next) {
        let folders = package.dependencies.iter().map(|used| used.path.clone());
        for folder in folders.flatten().collect::<Vec<_>>() {
            let manifest = folder.join("Cargo.toml");
            let is_known = packages.iter().any(|own| own.manifest_path == manifest);
            if folder.starts_with(root) && !is_known {
                let inside = metadata_of(folder.as_std_path());
                packages.extend(inside.into_iter().flat_map(|inside| inside.packages));
            }
        }
        next += 1;
    }
    packages
}

fn development_folders_in(target: &Path) -> Vec<PathBuf> {
    let places = [PathBuf::new(), PathBuf::from("aratu")];
    let inside = |place: PathBuf| {
        let names = names_in(&target.join(&place));
        let systems: Vec<PathBuf> = names.into_iter().map(|name| place.join(name)).collect();
        iter::once(place).chain(systems)
    };
    let places: BTreeSet<PathBuf> = places.into_iter().flat_map(inside).collect();
    let profiles = places.into_iter().map(|place| place.join(PROFILE));
    let is_built = |profile: &PathBuf| target.join(profile).join(".cargo-lock").exists();
    profiles.filter(is_built).collect()
}

fn names_in(folder: &Path) -> Vec<OsString> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.file_name()).collect()
}

// Cargo does so only with a folder that it makes itself.
fn leave_out_of_backups(last: &Path, new: &Path) {
    let _ = fs::copy(last.join("CACHEDIR.TAG"), new.join("CACHEDIR.TAG"));
    let mut mark = Command::new("xattr");
    if let Ok(mark) = run(mark.args(["-px", NOT_FOR_TIME_MACHINE]).arg(last)) {
        let mark: String = mark.split_whitespace().collect();
        let mut set = Command::new("xattr");
        let _ = run(set.args(["-wx", NOT_FOR_TIME_MACHINE, &mark]).arg(new));
    }
}

// Cargo builds a crate again if a file is newer than what was made of it.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        let mut names = names_in(from).into_iter();
        return names.try_for_each(|name| copy(&from.join(&name), &to.join(&name)));
    }
    fs::copy(from, to)?;
    let modified = from.metadata()?.modified()?;
    match File::options().append(true).open(to) {
        Ok(file) => file.set_modified(modified),
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const WHAT_LEAVES_MOST_FILES: [(&str, &str); 2] = [
        ("CARGO_INCREMENTAL", "0"),
        ("CARGO_PROFILE_DEV_DEBUG", "true"),
    ];

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("aratu-built-{name}-{}", std::process::id());
            let folder = env::temp_dir().join(name);
            fs::create_dir_all(&folder).expect("a folder");
            Self(folder.canonicalize().expect("a folder"))
        }

        fn package(&self, name: &str, dependencies: &str) -> PathBuf {
            let folder = self.0.join(name);
            let name = name.rsplit('/').next().unwrap_or(name);
            let manifest = format!(
                "[package]\nname = {name:?}\nedition = \"2024\"\n[dependencies]\n{dependencies}"
            );
            fs::create_dir_all(folder.join("src")).expect("a folder");
            fs::write(folder.join("Cargo.toml"), manifest).expect("a manifest");
            fs::write(folder.join("src/lib.rs"), "pub fn old() {}").expect("a library");
            folder
        }

        fn app(&self, name: &str, framework: &str) -> PathBuf {
            self.package(name, &format!("aratu = {{ path = \"../{framework}\" }}"))
        }
    }

    fn copy_crates(last: &Path, new: &Path) -> bool {
        let [last, new] = [last, new].map(|app| Workspace {
            target: app.join("target"),
            ..Workspace::at(app).expect("an app")
        });
        last.copy_crates_to(&new).expect("files that can be copied")
    }

    fn files_of(name: &str, app: &Path) -> Vec<String> {
        let folders = FOLDERS.iter().flat_map(|folder| {
            let folder = app.join("target/debug").join(folder);
            names_in(&folder)
        });
        let files = folders.map(|file| file.to_string_lossy().into_owned());
        files.filter(|file| file.contains(name)).collect()
    }

    // By their names: cargo tells of them as they are done, and an app may be done before the crate that it uses.
    fn build(app: &Path) -> Vec<(String, bool)> {
        let mut cargo = Command::new("cargo");
        cargo.args(["build", "--offline", "--message-format", "json"]);
        cargo.current_dir(app).env("CARGO_TARGET_DIR", "target");
        cargo.envs(WHAT_LEAVES_MOST_FILES);
        let output = cargo.output().expect("cargo");
        assert!(output.status.success(), "{output:?}");
        let messages = String::from_utf8(output.stdout).expect("text");
        let messages = messages.lines().map(serde_json::from_str::<Value>);
        let artifacts = messages.filter_map(|message| {
            let message = message.expect("a message");
            let is_fresh = message["fresh"].as_bool()?;
            Some((message["target"]["name"].as_str()?.to_owned(), is_fresh))
        });
        let by_name: BTreeSet<_> = artifacts.collect();
        by_name.into_iter().collect()
    }

    #[test]
    fn cargo_takes_the_crates_of_the_last_app_for_a_new_one() {
        let folder = Folder::new("fresh");
        folder.package("framework/aratu", "");
        let last = folder.app("reef", "framework/aratu");
        assert_eq!(
            build(&last),
            [("aratu".into(), false), ("reef".into(), false)]
        );

        let new = folder.app("tide", "framework/aratu");
        assert!(copy_crates(&last, &new));
        let copied = files_of("reef", &new);
        assert!(copied.is_empty(), "{copied:?}");
        assert!(new.join("target/CACHEDIR.TAG").exists());
        assert_eq!(
            build(&new),
            [("aratu".into(), true), ("tide".into(), false)]
        );
    }

    #[test]
    fn a_crate_in_the_folder_of_an_app_is_never_that_of_the_last_one() {
        let folder = Folder::new("inside");
        folder.package("framework/aratu", "");
        let [last, new] = ["reef", "tide"].map(|name| {
            let inside = |of: &str| format!("{name}/crates/{of}");
            folder.package(&inside("units"), "");
            folder.package(&inside("model"), "units = { path = \"../units\" }");
            folder.app(name, "framework/aratu\" }\nmodel = { path = \"crates/model")
        });
        let older_than_the_last_build = new.join("crates/units/src/lib.rs");
        fs::write(older_than_the_last_build, "pub fn new() {}").expect("other code");
        assert_eq!(build(&last).len(), 4);

        assert!(copy_crates(&last, &new));
        let fresh = build(&new).into_iter().filter(|(_, is_fresh)| *is_fresh);
        let fresh: Vec<String> = fresh.map(|(name, _)| name).collect();
        assert_eq!(fresh, ["aratu"]);
    }

    #[test]
    fn a_framework_that_changed_since_is_built_again() {
        let folder = Folder::new("changed");
        let framework = folder.package("framework/aratu", "");
        let last = folder.app("reef", "framework/aratu");
        build(&last);
        let new = folder.app("tide", "framework/aratu");
        assert!(copy_crates(&last, &new));
        fs::write(framework.join("src/lib.rs"), "pub fn new() {}").expect("a change");
        assert_eq!(
            build(&new),
            [("aratu".into(), false), ("tide".into(), false)]
        );
    }

    #[test]
    fn the_crates_of_another_framework_stay_where_they_are() {
        let folder = Folder::new("other");
        folder.package("one/aratu", "");
        folder.package("two/aratu", "");
        let last = folder.app("reef", "one/aratu");
        build(&last);
        let new = folder.app("tide", "two/aratu");
        assert!(!copy_crates(&last, &new));
        assert!(!new.join("target").exists());
    }

    #[test]
    fn an_app_that_is_being_built_lends_nothing() {
        let folder = Folder::new("busy");
        folder.package("framework/aratu", "");
        let last = folder.app("reef", "framework/aratu");
        build(&last);
        let new = folder.app("tide", "framework/aratu");
        let locks = LOCKS.map(|name| last.join("target/debug").join(name));
        for path in locks.iter().filter(|path| path.exists()) {
            let lock = File::open(path).expect("a lock of cargo");
            lock.lock().expect("a lock");
            assert!(!copy_crates(&last, &new), "{path:?}");
        }
        assert!(copy_crates(&last, &new));
    }

    #[test]
    fn a_workspace_that_gets_another_app_keeps_its_lock() {
        let folder = Folder::new("workspace");
        folder.package("framework/aratu", "");
        let last = folder.app("reef", "framework/aratu");
        build(&last);
        let new = folder.app("tide", "framework/aratu");
        fs::write(new.join("Cargo.lock"), "its own").expect("a lock");
        assert!(!copy_crates(&last, &new));
        let lock = fs::read_to_string(new.join("Cargo.lock")).expect("the lock");
        assert_eq!(lock, "its own");
    }

    #[test]
    fn an_app_may_have_its_target_elsewhere() {
        let folder = Folder::new("elsewhere");
        folder.package("framework/aratu", "");
        let app = folder.app("reef", "framework/aratu");
        fs::create_dir_all(app.join(".cargo")).expect("a folder");
        let settings = "[build]\ntarget-dir = \"../shared\"\n";
        fs::write(app.join(".cargo/config.toml"), settings).expect("the settings of cargo");
        let target = Workspace::at(&app).expect("an app").target;
        let of_the_tests = env::var_os("CARGO_TARGET_DIR").map(PathBuf::from);
        let shared = folder.0.join("shared");
        fs::create_dir_all(&shared).expect("a folder");
        let expected = of_the_tests.unwrap_or(shared);
        let [target, expected] =
            [target, expected].map(|path| path.canonicalize().expect("a folder"));
        assert_eq!(target, expected);
    }

    #[test]
    fn a_file_that_cannot_be_written_is_copied_too() {
        let folder = Folder::new("read-only");
        let [from, to] = ["from", "to"].map(|name| folder.0.join(name));
        fs::write(&from, "made by a build script").expect("a file");
        let mut permissions = from.metadata().expect("the file").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&from, permissions).expect("a file that is read alone");
        copy(&from, &to).expect("a copy");
        assert_eq!(fs::read(&to).expect("the copy"), b"made by a build script");
    }

    #[test]
    fn the_folders_of_tests_and_of_each_phone_are_found() {
        let folder = Folder::new("profiles");
        let built = ["debug", "aratu/debug", "aratu/aarch64-linux-android/debug"];
        for profile in built.iter().chain(&["release", "aratu/release"]) {
            fs::create_dir_all(folder.0.join(profile)).expect("a folder");
            File::create(folder.0.join(profile).join(".cargo-lock")).expect("a lock");
        }
        fs::create_dir_all(folder.0.join("pictures/debug")).expect("a folder");
        let found: HashSet<PathBuf> = development_folders_in(&folder.0).into_iter().collect();
        assert_eq!(found, built.map(PathBuf::from).into());
    }

    #[test]
    fn the_latest_projects_are_remembered_once() {
        let folder = Folder::new("list");
        let projects = Projects {
            list: folder.0.join("inside/projects"),
        };
        for number in [1, 2, 3, 1] {
            let project = PathBuf::from(format!("/apps/{number}"));
            projects.remember(&project).expect("a list");
        }
        let others = projects.others(Path::new("/apps/2"));
        assert_eq!(others, [Path::new("/apps/1"), Path::new("/apps/3")]);
        for number in 0..20 {
            let project = PathBuf::from(format!("/more/{number}"));
            projects.remember(&project).expect("a list");
        }
        assert_eq!(projects.others(Path::new("/")).len(), MOST_REMEMBERED);
    }
}
