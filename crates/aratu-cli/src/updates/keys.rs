//! The key that the updates of an app are signed with.

use std::path::{Path, PathBuf};
use std::{env, fs};

use anyhow::{Context, Result, ensure};
use aratu_patch::SecretKeyOfApp;

use super::Settings;
use crate::output::status;
use crate::project::Project;

const VARIABLE: &str = "ARATU_UPDATES_KEY";

pub(crate) fn write_key(project: &Project) -> Result<()> {
    let told = env::var(VARIABLE).ok();
    let itself = told.as_ref().and_then(|told| told.trim().parse().ok());
    let file = told.map_or_else(|| file_of(project), |told| Ok(told.into()))?;
    let secret = if let Some(secret) = itself {
        secret
    } else if file.exists() {
        status("Known", format!("{}", file.display()));
        read(&file)?
    } else {
        let secret = SecretKeyOfApp::generate();
        write_for_this_user_alone(&file, &secret.to_string())?;
        let told = format!(
            "{}: whoever has it can change what the app does, and without it there are no updates",
            file.display()
        );
        status("Kept", told);
        secret
    };
    let address = project.updates.as_ref().map(|updates| &*updates.address);
    println!(
        "[package.metadata.aratu.updates]\naddress = {:?}\nkey = \"{}\"",
        address.unwrap_or("https://example.com/updates"),
        secret.key()
    );
    Ok(())
}

pub(super) fn secret_of(project: &Project, settings: &Settings) -> Result<SecretKeyOfApp> {
    let secret = match env::var(VARIABLE) {
        Ok(told) => match told.trim().parse() {
            Ok(secret) => secret,
            Err(_) => read(Path::new(&told))?,
        },
        Err(_) => read(&file_of(project)?)?,
    };
    ensure!(
        secret.key().to_string() == settings.key,
        "this key is not that of the app: `Cargo.toml` has another `key`, and so has the app in the store"
    );
    Ok(secret)
}

fn file_of(project: &Project) -> Result<PathBuf> {
    let home = env::home_dir().context("this user has no home directory")?;
    let name = format!("{}.key", project.identifiers.apple);
    Ok(home.join(".aratu").join(name))
}

fn read(file: &Path) -> Result<SecretKeyOfApp> {
    let digits = fs::read_to_string(file).with_context(|| {
        let file = file.display();
        format!(
            "no key to sign with in {file}: {VARIABLE} chooses another file, or is the key itself"
        )
    })?;
    let secret = digits.trim().parse();
    secret.with_context(|| format!("{} is no key", file.display()))
}

fn write_for_this_user_alone(file: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    fs::create_dir_all(file.parent().unwrap_or(file))?;
    let mut options = fs::File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(file)?;
    writeln!(file, "{text}")?;
    Ok(())
}
