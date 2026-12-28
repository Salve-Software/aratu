//! The key that signs an app.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::sdk::{Sdk, java_tool};
use crate::command::run;

const PASSWORD_VARIABLE: &str = "ARATU_KEYSTORE_PASSWORD";
const DEBUG_PASSWORD: &str = "android";
const DEBUG_ALIAS: &str = "androiddebugkey";

pub(super) enum Key {
    Debug(PathBuf),
    Upload(PathBuf),
}

impl Key {
    pub(super) fn debug() -> Result<Self> {
        let home = env::home_dir().context("this user has no home directory")?;
        let keystore = home.join(".android/debug.keystore");
        if !keystore.exists() {
            fs::create_dir_all(home.join(".android"))?;
            let mut create = java_tool("keytool");
            create.args(["-genkeypair", "-keyalg", "RSA", "-keysize", "2048"]);
            create.args(["-validity", "10000", "-alias", DEBUG_ALIAS]);
            create.args(["-storepass", DEBUG_PASSWORD, "-keypass", DEBUG_PASSWORD]);
            create.args(["-dname", "CN=Android Debug,O=Android,C=US", "-keystore"]);
            run(create.arg(&keystore))?;
        }
        Ok(Self::Debug(keystore))
    }

    pub(super) fn upload() -> Result<Option<Self>> {
        let Some(keystore) = env::var_os("ARATU_KEYSTORE") else {
            return Ok(None);
        };
        if env::var_os(PASSWORD_VARIABLE).is_none() {
            bail!("{PASSWORD_VARIABLE} is not set");
        }
        Ok(Some(Self::Upload(keystore.into())))
    }

    pub(super) fn sign_apk(&self, sdk: &Sdk, apk: &Path) -> Result<()> {
        let mut sign = sdk.build_tool("apksigner")?;
        sign.arg("sign");
        match self {
            Self::Debug(keystore) => {
                sign.arg("--ks").arg(keystore);
                sign.args(["--ks-pass", &format!("pass:{DEBUG_PASSWORD}")]);
            }
            Self::Upload(keystore) => {
                sign.arg("--ks").arg(keystore);
                sign.args(["--ks-key-alias", &self.alias()?]);
                sign.args(["--ks-pass", &format!("env:{PASSWORD_VARIABLE}")]);
            }
        }
        run(sign.arg(apk)).map(drop)
    }

    pub(super) fn sign_bundle(&self, bundle: &Path) -> Result<()> {
        let alias = self.alias()?;
        let mut sign = self.java_tool("jarsigner");
        run(sign.arg(bundle).arg(alias)).map(drop)
    }

    fn alias(&self) -> Result<String> {
        if let Self::Debug(_) = self {
            return Ok(DEBUG_ALIAS.into());
        }
        if let Ok(alias) = env::var("ARATU_KEY_ALIAS") {
            return Ok(alias);
        }
        let listed = run(self.java_tool("keytool").arg("-list"))?;
        let mut aliases = aliases_in(&listed);
        match (aliases.next(), aliases.next()) {
            (Some(alias), None) => Ok(alias.into()),
            (None, _) => bail!("the keystore has no key"),
            _ => bail!("the keystore has several keys: set ARATU_KEY_ALIAS to one of them"),
        }
    }

    pub(super) fn fingerprint(&self) -> Result<String> {
        let mut list = self.java_tool("keytool");
        let told = run(list.args(["-list", "-v", "-alias", &self.alias()?]))?;
        let fingerprint = fingerprint_in(&told).context("the key has no SHA-256")?;
        Ok(fingerprint.to_owned())
    }

    fn java_tool(&self, name: &str) -> Command {
        let mut command = java_tool(name);
        command.arg("-J-Duser.language=en").arg("-keystore");
        match self {
            Self::Debug(keystore) => {
                command.arg(keystore);
                command.args(["-storepass", DEBUG_PASSWORD]);
            }
            Self::Upload(keystore) => {
                command.arg(keystore);
                command.args(["-storepass:env", PASSWORD_VARIABLE]);
            }
        }
        command
    }
}

fn fingerprint_in(told: &str) -> Option<&str> {
    let mut lines = told.lines().map(str::trim);
    lines.find_map(|line| line.strip_prefix("SHA256: "))
}

fn aliases_in(listed: &str) -> impl Iterator<Item = &str> {
    let keys = listed
        .lines()
        .filter(|line| line.contains("PrivateKeyEntry"));
    keys.filter_map(|line| line.split(", ").next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_known_by_its_fingerprint() {
        let told = "Alias name: upload\nCertificate fingerprints:\n\t SHA1: 5F:A1\n\t \
            SHA256: 77:0B:C4\nSignature algorithm name: SHA256withRSA\n";
        assert_eq!(fingerprint_in(told), Some("77:0B:C4"));
    }

    #[test]
    fn a_certificate_is_not_a_key_to_sign_with() {
        let listed = "Keystore type: PKCS12\n\nYour keystore contains 2 entries\n\n\
            upload, Dec 23, 2026, PrivateKeyEntry, \nCertificate fingerprint (SHA-256): 5F:A1\n\
            root, Dec 23, 2026, trustedCertEntry, \nCertificate fingerprint (SHA-256): 77:0B\n";
        assert_eq!(aliases_in(listed).collect::<Vec<_>>(), ["upload"]);
    }
}
