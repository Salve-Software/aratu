//! What Apple's systems read of an app in each of its languages.

use std::fs;
use std::path::Path;
use std::slice;

use anyhow::Result;
use plist::{Dictionary, Value};

use crate::project::{NAME, Project};

const KEYS_OF_NAME: [&str; 2] = ["CFBundleDisplayName", "CFBundleName"];

pub(super) fn add_to(info: &mut Dictionary, project: &Project) {
    let tags = &project.languages.tags;
    if let Some(first) = tags.first() {
        info.insert("CFBundleDevelopmentRegion".into(), first.clone().into());
        let tags = tags.iter().cloned().map(Value::String).collect();
        info.insert("CFBundleLocalizations".into(), Value::Array(tags));
    }
}

pub(super) fn write(project: &Project, resources: &Path) -> Result<()> {
    let languages = &project.languages;
    if languages.said.is_empty() {
        return Ok(());
    }
    for (place, tag) in languages.tags.iter().enumerate() {
        let folder = resources.join(format!("{tag}.lproj"));
        fs::create_dir_all(&folder)?;
        let texts = Value::Dictionary(texts_of(project, place));
        texts.to_file_binary(folder.join("InfoPlist.strings"))?;
    }
    Ok(())
}

fn texts_of(project: &Project, place: usize) -> Dictionary {
    let mut texts = Dictionary::new();
    for (key, text) in project.languages.texts_of(place) {
        let keys = match key {
            NAME => &KEYS_OF_NAME[..],
            _ => slice::from_ref(&key),
        };
        for key in keys {
            texts.insert((*key).into(), text.into());
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Said;
    use crate::languages::tests::languages;
    use crate::project::tests::project;

    #[test]
    fn each_language_has_the_name_and_the_reasons_for_permissions() {
        let mut project = project("tide");
        project.languages = languages(&["en", "pt-BR"]);
        let texts = |en: &str, pt: &str| {
            let texts = [("en", en), ("pt", pt)].map(|(tag, text)| (tag.into(), text.into()));
            Said::ByLanguage(texts.into())
        };
        let camera = "NSCameraUsageDescription";
        for (key, said) in [
            (NAME, texts("Tide", "Maré")),
            (camera, texts("To scan a code", "Para ler um código")),
        ] {
            project.languages.add(key, said).expect("two languages");
        }
        let mut info = Dictionary::new();
        add_to(&mut info, &project);
        let region = info.get("CFBundleDevelopmentRegion");
        assert_eq!(region.and_then(Value::as_string), Some("en"));
        let tags = info.get("CFBundleLocalizations").and_then(Value::as_array);
        let expected = ["en", "pt-BR"].map(|tag| Value::String(tag.into()));
        assert_eq!(tags.map(Vec::as_slice), Some(&expected[..]));

        let resources = std::env::temp_dir().join(format!("aratu-lproj-{}", std::process::id()));
        write(&project, &resources).expect("two folders");
        let file = resources.join("pt-BR.lproj/InfoPlist.strings");
        let texts: Dictionary = plist::from_file(file).expect("a property list");
        let expected = [
            ("CFBundleDisplayName", "Maré"),
            ("CFBundleName", "Maré"),
            (camera, "Para ler um código"),
        ];
        for (key, text) in expected {
            assert_eq!(texts.get(key).and_then(Value::as_string), Some(text));
        }
        assert_eq!(texts.len(), expected.len());
        fs::remove_dir_all(resources).expect("the folder of this test");
    }

    #[test]
    fn an_app_that_names_no_languages_says_nothing_of_them() {
        let mut info = Dictionary::new();
        add_to(&mut info, &project("tide"));
        assert!(info.is_empty());
    }
}
