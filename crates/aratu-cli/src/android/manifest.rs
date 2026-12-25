//! The `AndroidManifest.xml` of an app.

use std::collections::BTreeSet;

use super::{MIN_SDK, TARGET_SDK};
use crate::project::Project;

const TEMPLATE: &str = include_str!("../../templates/AndroidManifest.xml");
const LINK_FILTER: &str = include_str!("../../templates/link-filter.xml");
const INTERNET: &str = "android.permission.INTERNET";

pub(super) fn render(project: &Project, is_debuggable: bool) -> String {
    let mut permissions = project.permissions.clone();
    if is_debuggable {
        permissions.insert(INTERNET.into());
    }
    TEMPLATE
        .replace("{elements}", &project.application_elements)
        .replace("{icon}", icon_attribute(project))
        .replace("{identifier}", &project.identifiers.android)
        .replace("{build}", &project.build_number().to_string())
        .replace("{version}", &project.version.to_string())
        .replace("{min_sdk}", &MIN_SDK.to_string())
        .replace("{target_sdk}", &TARGET_SDK.to_string())
        .replace("{permissions}", &permission_elements(&permissions))
        .replace("{links}", &link_filters(&project.links))
        .replace("{name}", &escaped(&project.name))
        .replace("{debuggable}", &is_debuggable.to_string())
        .replace("{library}", &project.library())
}

fn icon_attribute(project: &Project) -> &'static str {
    match project.icon {
        Some(_) => "\n        android:icon=\"@mipmap/icon\"",
        None => "",
    }
}

fn permission_elements(permissions: &BTreeSet<String>) -> String {
    let element = |name: &String| {
        format!(
            "    <uses-permission android:name=\"{}\" />\n",
            escaped(name)
        )
    };
    permissions.iter().map(element).collect()
}

fn link_filters(schemes: &BTreeSet<String>) -> String {
    let filter = |scheme: &String| LINK_FILTER.replace("{scheme}", &escaped(scheme));
    schemes.iter().map(filter).collect()
}

// aapt2 also reads references and escapes in an attribute, which start with `@`, `?` and `\`.
fn escaped(text: &str) -> String {
    let mut result = String::new();
    for (at, letter) in text.chars().enumerate() {
        match letter {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '"' => result.push_str("&quot;"),
            '\\' => result.push_str("\\\\"),
            '@' | '?' if at == 0 => result.extend(['\\', letter]),
            _ => result.push(letter),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn a_name_can_have_any_character() {
        assert_eq!(
            escaped("Peixe & \"Cia\" <3"),
            "Peixe &amp; &quot;Cia&quot; &lt;3"
        );
        assert_eq!(escaped("@home"), "\\@home");
        assert_eq!(escaped("me@home"), "me@home");
    }

    #[test]
    fn each_link_opens_the_app() {
        let filters = link_filters(&BTreeSet::from(["notes".into(), "notes-beta".into()]));
        assert_eq!(filters.matches("android.intent.action.VIEW").count(), 2);
        assert!(filters.contains("<data android:scheme=\"notes-beta\" />"));
    }

    #[test]
    fn the_elements_of_a_dependency_have_the_identifier_of_the_app() {
        let mut project = project("shopping-list");
        project.application_elements =
            "<provider android:authorities=\"{identifier}.shared\" />\n".into();
        let manifest = render(&project, false);
        let application = manifest.split("</activity>").nth(1).expect("an activity");
        let element = "<provider android:authorities=\"com.example.shoppinglist.shared\" />";
        assert!(application.contains(element));
    }

    #[test]
    fn each_permission_has_an_element() {
        let permissions = BTreeSet::from(["a.B".into(), "a.C".into()]);
        let elements = permission_elements(&permissions);
        assert_eq!(elements.lines().count(), 2);
        assert!(elements.contains("<uses-permission android:name=\"a.C\" />"));
    }
}
