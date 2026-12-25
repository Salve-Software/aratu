//! Creates a project from the template.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::output::status;
use crate::project::{check_identifier_for_both, default_identifier, title_of};

const FILES: [(&str, &str); 4] = [
    (
        "Cargo.toml",
        include_str!("../templates/project/Cargo.toml.txt"),
    ),
    (
        ".gitignore",
        include_str!("../templates/project/gitignore.txt"),
    ),
    ("icon.svg", include_str!("../templates/project/icon.svg")),
    (
        "src/lib.rs",
        include_str!("../templates/project/lib.rs.txt"),
    ),
    (
        "src/main.rs",
        include_str!("../templates/project/main.rs.txt"),
    ),
];

pub(crate) fn create(path: &Path, identifier: Option<String>) -> Result<()> {
    let package = path.file_name().and_then(|name| name.to_str());
    let package = package.context("the project needs a name")?;
    check_package(package)?;
    let identifier = identifier.unwrap_or_else(|| default_identifier(package));
    check_identifier_for_both(&identifier)?;
    if path.exists() {
        bail!("{} already exists", path.display());
    }

    for (name, template) in FILES {
        let content = template
            .replace("{package}", package)
            .replace("{library}", &package.replace('-', "_"))
            .replace("{name}", &title_of(package))
            .replace("{identifier}", &identifier)
            .replace("{framework}", &framework_dependency());
        let file = path.join(name);
        fs::create_dir_all(file.parent().unwrap_or(path))?;
        fs::write(&file, content).with_context(|| file.display().to_string())?;
    }
    status("Created", path.display());
    status("Next", format!("cd {} && aratu run", path.display()));
    Ok(())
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

fn framework_dependency() -> String {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("aratu");
    if checkout.is_dir() {
        format!("{{ path = '{}' }}", checkout.display())
    } else {
        format!("{:?}", env!("CARGO_PKG_VERSION"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
