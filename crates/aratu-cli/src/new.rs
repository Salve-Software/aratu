//! Creates a project from the template.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::built::Projects;
use crate::output::status;
use crate::project::{check_identifier_for_both, default_identifier, title_of};

macro_rules! of_starter {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../../examples/starter/", $name)),
        )
    };
}

const IN_A_BRANCH: &str = "-dev";
const FILES: [(&str, &str); 4] = [
    (
        "AGENTS.md",
        include_str!("../templates/project/AGENTS.md.txt"),
    ),
    (
        "Cargo.toml",
        include_str!("../templates/project/Cargo.toml.txt"),
    ),
    (
        ".gitignore",
        include_str!("../templates/project/gitignore.txt"),
    ),
    ("icon.svg", include_str!("../templates/project/icon.svg")),
];
const CODE: [(&str, &str); 11] = [
    of_starter!("src/lib.rs"),
    of_starter!("src/main.rs"),
    of_starter!("src/tests.rs"),
    of_starter!("src/welcome.rs"),
    of_starter!("src/welcome/movement.rs"),
    of_starter!("src/welcome/blade.svg"),
    of_starter!("src/welcome/blade_dark.svg"),
    of_starter!("src/welcome/finger.svg"),
    of_starter!("src/welcome/finger_dark.svg"),
    of_starter!("src/welcome/palm.svg"),
    of_starter!("src/welcome/palm_dark.svg"),
];

pub(crate) fn create(path: &Path, identifier: Option<String>) -> Result<()> {
    let package = path.file_name().and_then(|name| name.to_str());
    let package = package.context("a project has the name of its folder: `aratu new my-app`")?;
    check_package(package)?;
    let identifier = identifier.unwrap_or_else(|| default_identifier(package));
    check_identifier_for_both(&identifier)?;
    if path.exists() {
        bail!("{} already exists", path.display());
    }

    write(path, package, &identifier)?;
    status("Created", path.display());
    if let Some(last) = begin_with_built_crates(path) {
        let last = last.display();
        status("Copied", format!("the crates that {last} built"));
    }
    status("Next", format!("cd {} && aratu run", path.display()));
    Ok(())
}

fn write(path: &Path, package: &str, identifier: &str) -> Result<()> {
    let title = title_of(package);
    let files = FILES.map(|(name, template)| {
        let content = template
            .replace("{package}", package)
            .replace("{name}", &title)
            .replace("{identifier}", identifier)
            .replace("{framework}", &framework_of(env!("CARGO_PKG_VERSION")));
        (name, content)
    });
    let code = CODE.map(|(name, example)| {
        let content = example
            .replace("Starter", &title)
            .replace("starter", &package.replace('-', "_"));
        (name, content)
    });
    for (name, content) in files.into_iter().chain(code) {
        let file = path.join(name);
        fs::create_dir_all(file.parent().unwrap_or(path))?;
        fs::write(&file, content).with_context(|| file.display().to_string())?;
    }
    Ok(())
}

fn begin_with_built_crates(path: &Path) -> Option<PathBuf> {
    let projects = Projects::of_the_user()?;
    let path = path.canonicalize().ok()?;
    let last = projects.copy_crates_to(&path);
    let _ = projects.remember(&path);
    last
}

fn check_package(name: &str) -> Result<()> {
    let is_valid = name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-');
    if !is_valid {
        bail!("invalid name {name:?}: use lowercase letters, digits and dashes, like my-app");
    }
    Ok(())
}

// A tool that was built from a branch goes with the code beside it, and a released one with its version.
fn framework_of(version: &str) -> String {
    if version.ends_with(IN_A_BRANCH) {
        let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("aratu");
        format!("path = '{}'", checkout.display())
    } else {
        let repository = env!("CARGO_PKG_REPOSITORY");
        format!("git = {repository:?}, tag = \"v{version}\"")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::process::Command;

    use cargo_metadata::MetadataCommand;

    use super::*;
    use crate::command;

    #[test]
    fn a_new_project_has_its_own_names_everywhere() {
        let folder = std::env::temp_dir().join(format!("aratu-new-{}", std::process::id()));
        let project = folder.join("low-tide");
        write(&project, "low-tide", "com.example.lowtide").expect("a new project");
        let read = |name| fs::read_to_string(project.join(name)).expect(name);
        for (name, _) in FILES {
            let words = ["{package}", "{name}", "{identifier}", "{framework}"];
            let left = words.into_iter().find(|word| read(name).contains(word));
            assert_eq!(left, None, "in {name}");
        }
        for (name, _) in CODE {
            assert!(!read(name).to_lowercase().contains("starter"), "{name}");
        }
        assert!(read("src/lib.rs").contains("screen(\"Low Tide\")"));
        assert!(read("src/main.rs").contains("low_tide::run()"));
        assert!(read("AGENTS.md").starts_with("# Working on Low Tide\n"));
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn a_new_project_has_all_files_of_the_example() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/starter");
        let mut there = BTreeSet::new();
        let mut folders = vec![example.join("src")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).expect("a folder").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if entry.file_name() != ".DS_Store" {
                    let name = path.strip_prefix(&example).expect("a file of the example");
                    there.insert(name.to_string_lossy().into_owned());
                }
            }
        }
        let written: BTreeSet<_> = CODE.iter().map(|(name, _)| (*name).to_owned()).collect();
        assert_eq!(written, there);
    }

    #[test]
    fn a_new_project_opens_in_the_color_that_it_has() {
        let manifest = FILES.iter().find(|(name, _)| *name == "Cargo.toml");
        let (_, manifest) = manifest.expect("a manifest");
        let (_, code) = CODE[0];
        for (setting, field) in [("background", "Rgba"), ("dark-background", "Some(Rgba")] {
            let line = manifest.lines().find_map(|line| {
                let color = line.strip_prefix(setting)?.strip_prefix(" = \"#")?;
                color.strip_suffix('"')
            });
            let color = line.expect("a color of the launch");
            let written = format!(
                "{}: {field}::hex(0x{color})",
                setting.replace("dark-", "dark_")
            );
            assert!(code.contains(&written), "{written}");
        }
    }

    #[test]
    fn a_new_project_has_the_version_of_its_tool() {
        let beta = framework_of("0.2.0-beta.1");
        let expected = "git = \"https://github.com/Salve-Software/aratu\", tag = \"v0.2.0-beta.1\"";
        assert_eq!(beta, expected);
        assert!(framework_of("0.0.0-dev").starts_with("path = '"));
    }

    #[test]
    fn a_new_app_does_not_optimize_what_runs_in_the_compiler() {
        let manifest = FILES.iter().find(|(name, _)| *name == "Cargo.toml");
        let (_, manifest) = manifest.expect("a manifest");
        let of_all_others = "[profile.dev.package.\"*\"]";
        assert!(
            !manifest.contains(of_all_others),
            "cargo takes {of_all_others} for macros and build scripts too"
        );
    }

    #[test]
    fn the_tests_of_a_new_project_are_one_program() {
        let folder = std::env::temp_dir().join(format!("aratu-tests-{}", std::process::id()));
        let project = folder.join("low-tide");
        write(&project, "low-tide", "com.example.lowtide").expect("a new project");
        let mut cargo = MetadataCommand::new();
        let read = cargo.current_dir(&project).no_deps().exec();
        let targets = &read.expect("a manifest that cargo takes").packages[0].targets;
        let tested = targets
            .iter()
            .filter(|target| target.test || target.doctest);
        let tested: Vec<&str> = tested.map(|target| target.name.as_str()).collect();
        assert_eq!(tested, ["low_tide"]);
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn a_new_app_builds_few_crates() {
        let most = [
            ("aarch64-apple-darwin", 76),
            ("aarch64-apple-ios-sim", 75),
            ("aarch64-linux-android", 96),
        ];
        for (target, most) in most {
            let mut tree = Command::new("cargo");
            tree.args(["tree", "--package", "starter", "--edges", "normal,build"]);
            tree.args(["--target", target, "--prefix", "none", "--format", "{p}"]);
            tree.args(["--color", "never"]);
            let tree = command::run(&mut tree).expect("the crates of the starter");
            let lines = tree.lines().filter(|line| !line.is_empty());
            let crates: BTreeSet<_> = lines.map(|line| line.trim_end_matches(" (*)")).collect();
            let count = crates.len();
            assert!(count <= most, "{count} crates for {target}: {crates:#?}");
        }
    }

    #[test]
    fn a_name_is_one_that_cargo_and_the_file_systems_take() {
        for valid in ["notes", "my-app", "app2"] {
            assert!(check_package(valid).is_ok(), "{valid}");
        }
        for invalid in ["", "My-App", "2app", "my app", "água"] {
            assert!(check_package(invalid).is_err(), "{invalid}");
        }
    }
}
