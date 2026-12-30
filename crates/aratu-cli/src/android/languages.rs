//! The resources that tell Android which languages an app has, and its name in each of them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;

use super::manifest::escaped;
use crate::cache::write_folder;
use crate::project::{NAME, Project};

pub(super) const NAME_REFERENCE: &str = "@string/app_name";
pub(super) const LIST_REFERENCE: &str = "@xml/locales_config";
const OLD_NAMES_IN_FOLDERS: [(&str, &str); 3] = [("he", "iw"), ("id", "in"), ("yi", "ji")];

// Returns whether the app has any.
pub(super) fn write(project: &Project, directory: &Path) -> Result<bool> {
    write_folder(directory, &files(project))?;
    Ok(!project.languages.tags.is_empty())
}

// The first language is also what Android takes for all others. It has a folder of its own too, or
// Android would prefer the second one of the user.
fn files(project: &Project) -> BTreeMap<String, String> {
    let languages = &project.languages;
    let mut files = BTreeMap::new();
    if languages.tags.is_empty() {
        return files;
    }
    let names = languages.said.get(NAME);
    let names_in = |place: usize| {
        let name = names.map_or(&project.name, |names| &names[place]);
        strings(&BTreeMap::from([("app_name".into(), &**name)]))
    };
    files.insert("values/strings.xml".into(), names_in(0));
    for (place, tag) in languages.tags.iter().enumerate() {
        files.insert(format!("{}/strings.xml", folder_of(tag)), names_in(place));
    }
    files.insert("xml/locales_config.xml".into(), list(&languages.tags));
    files
}

pub(super) fn those_of_app(tags: &[String], folders: &[String]) -> Option<String> {
    let mut kept: BTreeSet<String> = tags.iter().map(|tag| qualifier_of(tag)).collect();
    for tag in tags {
        let language = tag.split('-').next().unwrap_or_default();
        let old_name = OLD_NAMES_IN_FOLDERS
            .iter()
            .find(|(name, _)| *name == language);
        let names = [Some(language), old_name.map(|(_, old)| *old)];
        let is_same = |folder: &&String| {
            let folder = folder.strip_prefix("b+").unwrap_or(folder);
            names.contains(&folder.split(['+', '-']).next())
        };
        kept.extend(folders.iter().filter(is_same).cloned());
    }
    let kept: Vec<String> = kept.into_iter().collect();
    (!kept.is_empty()).then(|| kept.join(","))
}

fn qualifier_of(tag: &str) -> String {
    format!("b+{}", tag.replace('-', "+"))
}

pub(super) fn folder_of(tag: &str) -> String {
    format!("values-{}", qualifier_of(tag))
}

pub(super) fn strings(texts: &BTreeMap<String, &str>) -> String {
    let string = |(name, text): (&String, &&str)| {
        let text = escaped(text).replace('\'', "\\'");
        let text = text.replace("&quot;", "\\&quot;");
        format!("    <string name=\"{name}\">{text}</string>\n")
    };
    let strings: String = texts.iter().map(string).collect();
    format!("<resources>\n{strings}</resources>\n")
}

fn list(tags: &[String]) -> String {
    let locale = |tag: &String| format!("    <locale android:name=\"{tag}\" />\n");
    let locales: String = tags.iter().map(locale).collect();
    let namespace = "http://schemas.android.com/apk/res/android";
    format!("<locale-config xmlns:android=\"{namespace}\">\n{locales}</locale-config>\n")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::languages::Said;
    use crate::languages::tests::languages;
    use crate::project::tests::project;

    fn app() -> Project {
        let mut project = project("tide");
        project.languages = languages(&["en", "pt-BR"]);
        let texts = [("en", "Dana's \"Tide\""), ("pt", "@Maré")];
        let texts = texts.map(|(tag, text)| (tag.to_owned(), text.to_owned()));
        let names = Said::ByLanguage(texts.into());
        project.name = project.languages.add(NAME, names).expect("two languages");
        project
    }

    #[test]
    fn an_sdk_speaks_the_languages_of_the_app() {
        let tags = |tags: &[&str]| tags.iter().map(|tag| (*tag).to_owned()).collect::<Vec<_>>();
        let folders = tags(&[
            "pt",
            "pt-rBR",
            "pt-rPT",
            "b+pt+Latn",
            "ptx",
            "land",
            "iw",
            "en-rGB",
        ]);
        let kept = |languages: &[&str]| those_of_app(&tags(languages), &folders);
        assert_eq!(
            kept(&["pt"]).as_deref(),
            Some("b+pt,b+pt+Latn,pt,pt-rBR,pt-rPT")
        );
        assert_eq!(kept(&["he"]).as_deref(), Some("b+he,iw"));
        assert_eq!(
            kept(&["pt-BR", "en"])
                .as_deref()
                .map(|it| it.split(',').count()),
            Some(7)
        );
        assert_eq!(kept(&[]), None, "the app did not say in which it speaks");
    }

    #[test]
    fn each_language_has_the_name_of_the_app() {
        let files = files(&app());
        let name_in = |folder: &str| {
            let file = &files[&format!("{folder}/strings.xml")];
            let name = file.split("app_name\">").nth(1);
            name.and_then(|name| name.split('<').next()).expect(folder)
        };
        let english = r"Dana\'s \&quot;Tide\&quot;";
        assert_eq!(name_in("values"), english);
        assert_eq!(name_in("values-b+en"), english);
        assert_eq!(name_in("values-b+pt+BR"), r"\@Maré");
        let list = &files["xml/locales_config.xml"];
        assert!(list.contains("<locale android:name=\"pt-BR\" />"));
        assert_eq!((files.len(), list.matches("<locale ").count()), (4, 2));
    }

    #[test]
    fn a_language_that_is_gone_leaves_no_folder() {
        let folder = std::env::temp_dir().join(format!("aratu-values-{}", std::process::id()));
        let directory = folder.join("res");
        fs::create_dir_all(&folder).expect("a folder");
        let mut project = app();
        assert!(write(&project, &directory).expect("two languages"));
        let changed = |file: &str| {
            let metadata = fs::metadata(directory.join(file)).expect(file);
            metadata.modified().expect("a time")
        };
        let before = changed("values/strings.xml");
        write(&project, &directory).expect("the same");
        assert_eq!(changed("values/strings.xml"), before);

        project.languages = languages(&["en"]);
        write(&project, &directory).expect("one language");
        assert!(!directory.join("values-b+pt+BR").exists());
        project.languages = languages(&[]);
        assert!(!write(&project, &directory).expect("none"));
        fs::remove_dir_all(folder).expect("the folder of this test");
    }
}
