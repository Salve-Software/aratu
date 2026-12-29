//! The resource that tells Android whose passwords the app shares.

use std::fs;
use std::path::Path;

use anyhow::Result;

use crate::cache::remake_folder;
use crate::project::Project;
use crate::web_links::file_for_android;

const ELEMENT: &str = "        <meta-data android:name=\"asset_statements\" \
                       android:resource=\"@string/aratu_asset_statements\" />\n";

pub(super) fn element(project: &Project) -> &'static str {
    if project.sites_with_passwords.is_empty() {
        ""
    } else {
        ELEMENT
    }
}

// Returns whether the app has any.
pub(super) fn write(project: &Project, directory: &Path) -> Result<bool> {
    let strings = strings(project);
    remake_folder(directory, &strings, &[], || {
        let values = directory.join("values");
        fs::create_dir_all(&values)?;
        Ok(fs::write(
            values.join("aratu_asset_statements.xml"),
            &strings,
        )?)
    })?;
    Ok(!project.sites_with_passwords.is_empty())
}

fn strings(project: &Project) -> String {
    let sites = project.sites_with_passwords.iter();
    let include =
        |site: &String| format!("{{\\\"include\\\": \\\"{}\\\"}}", file_for_android(site));
    let statements = sites.map(include).collect::<Vec<_>>().join(", ");
    format!(
        "<resources>\n    <string name=\"aratu_asset_statements\" translatable=\"false\">\
         [{statements}]</string>\n</resources>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn an_app_names_the_files_of_the_sites_whose_passwords_it_shares() {
        let mut project = project("boats");
        assert_eq!(element(&project), "");
        project.sites_with_passwords = ["a.example", "b.example"].map(String::from).into();
        assert!(element(&project).contains("@string/aratu_asset_statements"));
        let told = strings(&project).replace("\\\"", "\"");
        assert!(told.contains(
            "[{\"include\": \"https://a.example/.well-known/assetlinks.json\"}, \
             {\"include\": \"https://b.example/.well-known/assetlinks.json\"}]"
        ));
    }
}
