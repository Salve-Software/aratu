//! Who made an SDK, in the words of Xcode. The App Store asks for it of the SDKs that many apps have.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};
use plist::{Dictionary, Value};

use super::xcframework::Slice;
use crate::cache::files_in;
use crate::command::run;
use crate::output::warn;

struct Signature {
    identifier: String,
    team: Option<String>,
    hashes: Vec<Value>,
    certificates: Vec<Value>,
}

pub(super) fn write_all(slices: &[Slice], folder: &Path) -> Result<()> {
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    fs::create_dir_all(folder)?;
    let mut changed = Vec::new();
    for slice in slices {
        let [published, library] = [&slice.published, &slice.library].map(|path| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        });
        let mut signature = Signature::read(&slice.published, &folder.with_extension("work"))?;
        let mut verify = Command::new("codesign");
        verify.arg("--verify").arg(&slice.published);
        if signature.is_some() && run(&mut verify).is_err() {
            signature = None;
            changed.push(published.clone());
        }
        let file = folder.join(format!("{published}-ios.signature"));
        Value::Dictionary(describe(signature, library)).to_file_xml(file)?;
    }
    if !changed.is_empty() {
        warn(
            "Signature",
            format!(
                "App Store Connect may refuse what is not as its maker signed it. Keep these whole, also \
                 what they have for other systems: {}",
                changed.join(", ")
            ),
        );
    }
    Ok(())
}

// The first word is misspelt where it is read, too.
fn describe(signature: Option<Signature>, library: String) -> Dictionary {
    let mut all = Dictionary::new();
    let mut metadata = Dictionary::new();
    metadata.insert("library".into(), library.into());
    metadata.insert("platform".into(), "ios".into());
    all.insert("metadata".into(), metadata.into());
    all.insert("isSecureTimestamp".into(), false.into());
    all.insert("signed".into(), signature.is_some().into());
    if let Some(signature) = signature {
        all.insert("bundleIndentifier".into(), signature.identifier.into());
        all.insert("cdhashes".into(), signature.hashes.into());
        all.insert("certificates".into(), signature.certificates.into());
        all.insert("source".into(), "embedded".into());
        if let Some(team) = signature.team {
            all.insert("signatureIdentifier".into(), team.into());
            all.insert("signatureType".into(), "AppleDeveloperProgram".into());
        }
    }
    all
}

impl Signature {
    fn read(xcframework: &Path, work: &Path) -> Result<Option<Self>> {
        if work.exists() {
            fs::remove_dir_all(work)?;
        }
        fs::create_dir_all(work)?;
        let certificates = work.join("certificate");
        let mut ask = Command::new("codesign");
        ask.args(["--display", "--verbose=4"]);
        ask.arg(format!("--extract-certificates={}", certificates.display()));
        let told = ask.arg(xcframework).output();
        let told = told.context("cannot run `codesign`")?;
        if !told.status.success() {
            return Ok(None);
        }
        let files = files_in(work)?;
        let certificates = files.iter().map(|file| Ok(Value::Data(fs::read(file)?)));
        let told = String::from_utf8_lossy(&told.stderr);
        Ok(Some(Self::told(
            &told,
            certificates.collect::<Result<_>>()?,
        )))
    }

    fn told(told: &str, certificates: Vec<Value>) -> Self {
        let value_of = |name: &str| {
            let mut lines = told.lines();
            lines.find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        };
        let hashes = told.lines().filter_map(|line| {
            let (_kind, digits) = line.strip_prefix("CandidateCDHash ")?.split_once('=')?;
            Some(Value::Data(bytes_of(digits)?))
        });
        let team = value_of("TeamIdentifier").filter(|team| *team != "not set");
        Self {
            identifier: value_of("Identifier").unwrap_or_default().to_owned(),
            team: team.map(Into::into),
            hashes: hashes.collect(),
            certificates,
        }
    }
}

fn bytes_of(digits: &str) -> Option<Vec<u8>> {
    let pairs = digits.as_bytes().chunks(2);
    let byte = |pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
    pairs.map(byte).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signature_tells_its_maker_and_all_of_its_hashes() {
        let told = "Executable=/sdk/Info.plist\nIdentifier=Chat\nCandidateCDHash sha1=aab2\n\
            CandidateCDHashFull sha1=aab2ff\nCandidateCDHash sha256=028b2f\nCDHash=028b2f\n\
            Authority=Apple Distribution: Chat, Inc. (TEAM1)\nTeamIdentifier=TEAM1\n";
        let signature = Signature::told(told, vec![Value::Data(vec![1])]);
        let all = describe(Some(signature), "Chat.framework".into());
        assert_eq!(all["bundleIndentifier"], "Chat".into());
        assert_eq!(all["signatureIdentifier"], "TEAM1".into());
        let hashes = [vec![0xaa, 0xb2], vec![0x02, 0x8b, 0x2f]].map(Value::Data);
        assert_eq!(all["cdhashes"].as_array().expect("a list"), &hashes);
        assert_eq!(all["signed"], true.into());

        let by_itself = Signature::told("Identifier=Chat\nTeamIdentifier=not set\n", Vec::new());
        assert_eq!(by_itself.team, None);
        assert_eq!(
            describe(None, "Chat.framework".into())["signed"],
            false.into()
        );
    }
}
