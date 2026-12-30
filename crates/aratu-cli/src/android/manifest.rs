//! The `AndroidManifest.xml` of an app, and that of one which another app shows.

use std::collections::BTreeSet;

use super::languages::{LIST_REFERENCE, NAME_REFERENCE};
use super::{MIN_SDK, TARGET_SDK, launch, passwords, widgets};
use crate::project::{Orientation, Project};
use crate::web_links::WebLink;

const TEMPLATE: &str = include_str!("../../templates/AndroidManifest.xml");
const LIBRARY: &str = include_str!("../../templates/LibraryManifest.xml");
const LINK_FILTER: &str = include_str!("../../templates/link-filter.xml");
const WEB_LINK_FILTER: &str = include_str!("../../templates/web-link-filter.xml");
const INTERNET: &str = "android.permission.INTERNET";
// The HTTP engine of the system needs both.
const NETWORK_STATE: &str = "android.permission.ACCESS_NETWORK_STATE";
const FILLED_BY_GRADLE: &str = "${applicationId}";
// Without a certificate: from the computer beside it, whose address is another one in each network.
const ANY_SERVER: &str = "android:usesCleartextTraffic=\"true\"";
const LOCAL_SERVERS: &str = "android:networkSecurityConfig=\"@xml/aratu_network\"";
const HARDWARE_ASKED_FOR_BY_PERMISSIONS: [(&str, &[&str]); 5] = [
    ("CAMERA", &["camera", "camera.autofocus"]),
    ("RECORD_AUDIO", &["microphone"]),
    ("ACCESS_COARSE_LOCATION", &["location"]),
    ("ACCESS_FINE_LOCATION", &["location"]),
    ("CALL_PHONE", &["telephony"]),
];

pub(super) fn render(project: &Project, is_debuggable: bool) -> String {
    let mut permissions = project.permissions.clone();
    if is_debuggable {
        permissions.insert(INTERNET.into());
    }
    TEMPLATE
        .replace("{elements}", &elements(project))
        .replace("{icon}", icon_attribute(project))
        .replace("{theme}", launch::THEME)
        .replace("{activity}", &project.activity)
        .replace("{orientation}", orientation_attribute(project))
        .replace("{identifier}", &project.identifiers.android)
        .replace("{build}", &project.build_number().to_string())
        .replace("{version}", &project.version.to_string())
        .replace("{min_sdk}", &MIN_SDK.to_string())
        .replace("{target_sdk}", &TARGET_SDK.to_string())
        .replace("{permissions}", &permission_elements(permissions))
        .replace("{queries}", &queries(&project.opens))
        .replace("{links}", &link_filters(&project.links))
        .replace("{web_links}", &web_link_filters(&project.web_links))
        .replace("{passwords}", passwords::element(project))
        .replace("{languages}", &language_attributes(project))
        .replace("{name}", &label(project))
        .replace("{debuggable}", &is_debuggable.to_string())
        .replace(
            "{network}",
            if is_debuggable {
                ANY_SERVER
            } else {
                LOCAL_SERVERS
            },
        )
        .replace("{library}", &project.library())
}

pub(super) fn render_library(project: &Project) -> String {
    let elements = elements(project).replace("{identifier}", FILLED_BY_GRADLE);
    LIBRARY
        .replace("{elements}", &elements)
        .replace("{orientation}", orientation_attribute(project))
        .replace("{identifier}", &project.identifiers.android)
        .replace("{min_sdk}", &MIN_SDK.to_string())
        .replace(
            "{permissions}",
            &permission_elements(project.permissions.clone()),
        )
        .replace("{queries}", &queries(&project.opens))
        .replace("{features}", &optional_hardware(&project.permissions))
        .replace("{library}", &project.library())
}

fn elements(project: &Project) -> String {
    project.application_elements.clone() + &widgets::receivers(project)
}

fn optional_hardware(permissions: &BTreeSet<String>) -> String {
    let is_asked = |permission| permissions.contains(&format!("android.permission.{permission}"));
    let asked = HARDWARE_ASKED_FOR_BY_PERMISSIONS.iter();
    let parts = asked.filter(|(permission, _)| is_asked(permission));
    let parts: BTreeSet<&str> = parts.flat_map(|(_, parts)| *parts).copied().collect();
    let element = |part: &&str| {
        let name = format!("android:name=\"android.hardware.{part}\"");
        format!("    <uses-feature {name} android:required=\"false\" />\n")
    };
    parts.iter().map(element).collect()
}

fn label(project: &Project) -> String {
    if project.languages.tags.is_empty() {
        escaped(&project.name)
    } else {
        NAME_REFERENCE.into()
    }
}

fn language_attributes(project: &Project) -> String {
    if project.languages.tags.is_empty() {
        return String::new();
    }
    let list = format!("android:localeConfig=\"{LIST_REFERENCE}\"");
    format!("\n        {list}\n        android:supportsRtl=\"true\"")
}

fn icon_attribute(project: &Project) -> &'static str {
    match project.icon {
        Some(_) => "\n        android:icon=\"@mipmap/icon\"",
        None => "",
    }
}

fn orientation_attribute(project: &Project) -> &'static str {
    match project.orientation {
        Orientation::Any => "",
        Orientation::Portrait => "\n            android:screenOrientation=\"portrait\"",
        Orientation::Landscape => "\n            android:screenOrientation=\"sensorLandscape\"",
    }
}

fn permission_elements(mut permissions: BTreeSet<String>) -> String {
    if permissions.contains(INTERNET) {
        permissions.insert(NETWORK_STATE.into());
    }
    let element = |name: &String| {
        format!(
            "    <uses-permission android:name=\"{}\" />\n",
            escaped(name)
        )
    };
    permissions.iter().map(element).collect()
}

fn queries(schemes: &BTreeSet<String>) -> String {
    let query = |scheme: &String| {
        format!(
            "        <intent>\n            <action android:name=\"android.intent.action.VIEW\" />\n            \
             <data android:scheme=\"{}\" />\n        </intent>\n",
            escaped(scheme)
        )
    };
    let queries: String = schemes.iter().map(query).collect();
    if queries.is_empty() {
        return queries;
    }
    format!("    <queries>\n{queries}    </queries>\n")
}

fn link_filters(schemes: &BTreeSet<String>) -> String {
    let filter = |scheme: &String| LINK_FILTER.replace("{scheme}", &escaped(scheme));
    schemes.iter().map(filter).collect()
}

fn web_link_filters(links: &BTreeSet<WebLink>) -> String {
    let filter = |link: &WebLink| {
        let path = match link.path.as_str() {
            "" => String::new(),
            path => format!(" android:pathPrefix=\"{}\"", escaped(path)),
        };
        WEB_LINK_FILTER
            .replace("{host}", &link.host)
            .replace("{path}", &path)
    };
    links.iter().map(filter).collect()
}

// aapt2 also reads references and escapes in an attribute, which start with `@`, `?` and `\`.
pub(super) fn escaped(text: &str) -> String {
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
    use crate::languages::tests::languages;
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
    fn a_site_opens_the_app_once_it_agrees() {
        let mut project = project("boats");
        assert!(!render(&project, false).contains("autoVerify"));
        project.web_links = ["*.example.com", "example.org/boats"]
            .map(|link| WebLink::parse(&format!("https://{link}")).expect("a link"))
            .into();
        let manifest = render(&project, false);
        assert_eq!(manifest.matches("android:autoVerify=\"true\"").count(), 2);
        assert!(manifest.contains("android:scheme=\"https\" android:host=\"*.example.com\" />"));
        assert!(manifest.contains("host=\"example.org\" android:pathPrefix=\"/boats\" />"));
    }

    #[test]
    fn only_an_app_in_development_talks_to_all_servers_without_a_certificate() {
        let project = project("boats");
        let (in_development, shipped) = (render(&project, true), render(&project, false));
        assert!(in_development.contains(ANY_SERVER) && !in_development.contains(LOCAL_SERVERS));
        assert!(shipped.contains(LOCAL_SERVERS) && !shipped.contains(ANY_SERVER));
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
    fn the_manifest_asks_for_the_schemes_that_the_app_opens() {
        let mut project = project("shopping-list");
        assert!(!render(&project, false).contains("queries"));
        project.opens = BTreeSet::from(["maps".into(), "tel".into()]);
        let manifest = render(&project, false);
        let queries = manifest.split("queries>").nth(1).expect("the element");
        assert_eq!(queries.matches("android.intent.action.VIEW").count(), 2);
        assert!(queries.contains("<data android:scheme=\"tel\" />"));
    }

    #[test]
    fn an_app_that_uses_the_internet_reads_the_state_of_the_network() {
        let mut project = project("shopping-list");
        assert!(!render(&project, false).contains(NETWORK_STATE));
        project.permissions.insert(INTERNET.into());
        assert!(render(&project, false).contains(NETWORK_STATE));
    }

    #[test]
    fn a_library_adds_what_it_needs_to_the_app_around_and_opens_only_from_there() {
        let mut project = project("shopping-list");
        project.permissions.insert(INTERNET.into());
        project.opens.insert("maps".into());
        project.orientation = Orientation::Portrait;
        project.application_elements =
            "<provider android:authorities=\"{identifier}.shared\" />\n".into();
        let manifest = render_library(&project);
        assert!(manifest.contains("package=\"com.example.shoppinglist\""));
        assert!(manifest.contains("<provider android:authorities=\"${applicationId}.shared\" />"));
        assert!(
            manifest.contains("android:name=\"dev.aratu.library\" android:value=\"shopping_list\"")
        );
        assert!(manifest.contains(NETWORK_STATE) && manifest.contains("android:scheme=\"maps\""));
        assert!(manifest.contains("android:exported=\"false\""));
        assert!(manifest.contains("android:screenOrientation=\"portrait\" />"));
        assert!(!manifest.contains("LAUNCHER") && !manifest.contains("dev.aratu.AratuApplication"));
        assert!(!manifest.replace("${", "").contains('{'), "{manifest}");
        assert_eq!(changes_in(LIBRARY), changes_in(TEMPLATE));
    }

    #[test]
    fn a_library_takes_no_phones_from_the_app_around() {
        let mut project = project("shopping-list");
        let features = |project: &Project| {
            let manifest = render_library(project);
            let lines = manifest
                .lines()
                .filter(|line| line.contains("<uses-feature"));
            assert!(
                lines
                    .clone()
                    .all(|line| line.contains("android:required=\"false\""))
            );
            lines.count()
        };
        assert_eq!(features(&project), 1);
        project.permissions = [
            "CAMERA",
            "RECORD_AUDIO",
            "ACCESS_FINE_LOCATION",
            "WAKE_LOCK",
        ]
        .map(|name| format!("android.permission.{name}"))
        .into();
        assert_eq!(features(&project), 5);
    }

    fn changes_in(manifest: &str) -> Vec<&str> {
        let handled = manifest.split("android:configChanges=\"").nth(1);
        let handled = handled.and_then(|rest| rest.split('"').next());
        handled.expect("the changes").split('|').collect()
    }

    fn handled_changes() -> Vec<&'static str> {
        changes_in(TEMPLATE)
    }

    #[test]
    fn what_the_user_sets_for_all_apps_does_not_start_the_app_again() {
        let handled = handled_changes();
        for change in ["uiMode", "fontScale", "fontWeightAdjustment"] {
            assert!(handled.contains(&change), "{change}");
        }
    }

    #[test]
    fn a_phone_that_is_unfolded_or_gets_a_keyboard_does_not_start_the_app_again() {
        let handled = handled_changes();
        let when_unfolded = [
            "orientation",
            "screenLayout",
            "screenSize",
            "smallestScreenSize",
        ];
        let with_a_keyboard = ["keyboard", "keyboardHidden", "navigation", "touchscreen"];
        for change in when_unfolded.iter().chain(&with_a_keyboard) {
            assert!(handled.contains(change), "{change}");
        }
    }

    #[test]
    fn an_app_that_stays_upright_says_so() {
        let mut project = project("shopping-list");
        assert!(!render(&project, false).contains("screenOrientation"));
        project.orientation = Orientation::Portrait;
        let upright = "android:screenOrientation=\"portrait\">";
        assert!(render(&project, false).contains(upright));
    }

    #[test]
    fn an_app_with_languages_tells_them() {
        let mut project = project("shopping-list");
        let manifest = render(&project, false);
        assert!(manifest.contains("android:label=\"Shopping List\""));
        assert!(!manifest.contains("localeConfig") && !manifest.contains("supportsRtl"));
        project.languages = languages(&["en", "ar"]);
        let manifest = render(&project, false);
        assert!(manifest.contains("android:label=\"@string/app_name\""));
        assert!(manifest.contains("android:localeConfig=\"@xml/locales_config\""));
        assert!(!manifest.contains('{'), "{manifest}");
    }

    #[test]
    fn each_permission_has_an_element() {
        let permissions = BTreeSet::from(["a.B".into(), "a.C".into()]);
        let elements = permission_elements(permissions);
        assert_eq!(elements.lines().count(), 2);
        assert!(elements.contains("<uses-permission android:name=\"a.C\" />"));
    }
}
