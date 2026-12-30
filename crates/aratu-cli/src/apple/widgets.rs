//! The extension that shows the widgets of an app. Its sources in Swift are the same for all apps, but for the list of
//! the widgets.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

use anyhow::{Error, Result, anyhow};
use plist::{Dictionary, Value};

use super::{System, Toolchain};
use crate::cache::write_folder;
use crate::cargo::Output;
use crate::project::Project;
use crate::widgets::{Size, Widget, told_of_missing_code};

pub(super) const EXTENSION: &str = "Widgets";
pub(super) const GROUPS: &str = "com.apple.security.application-groups";
// Read by `aratu-widgets`, in the app and in the extension.
pub(super) const GROUP: &str = "AratuGroup";
const KIND: &str = "com.apple.widgetkit-extension";
const SOURCE: &str = include_str!("../../templates/widgets/Widgets.swift");
const HEADER: &str = include_str!("../../templates/widgets/Widgets-Bridging-Header.h");

pub(super) fn group(project: &Project) -> Option<String> {
    let has_widgets = !project.widgets.is_empty();
    has_widgets.then(|| format!("group.{}", project.identifiers.apple))
}

pub(super) fn folder(project: &Project) -> Option<PathBuf> {
    let work = project.target_directory.join("extensions");
    let folder = work.join(&project.package).join("sources").join(EXTENSION);
    (!project.widgets.is_empty()).then_some(folder)
}

pub(super) fn write_sources(project: &Project) -> Result<Option<PathBuf>> {
    let (Some(folder), Some(group)) = (folder(project), group(project)) else {
        return Ok(None);
    };
    let mut files = BTreeMap::from([
        ("Widgets.swift".into(), SOURCE.into()),
        ("Widgets-Bridging-Header.h".into(), HEADER.into()),
        ("All.swift".into(), list_of(&project.widgets)),
        ("Info.plist".into(), xml(information(&group))?),
        ("Widgets.entitlements".into(), xml(entitlements(&group))?),
    ]);
    for (place, tag) in project.languages.tags.iter().enumerate() {
        let texts = project.languages.texts_of(place);
        let texts = texts.filter(|(key, _)| key.starts_with("widget_"));
        let texts = texts.map(|(key, text)| (key.to_owned(), Value::from(text)));
        let texts: Dictionary = texts.collect();
        if !texts.is_empty() {
            let file = format!("{tag}.lproj/Localizable.strings");
            files.insert(file, xml(texts)?);
        }
    }
    fs::create_dir_all(folder.parent().unwrap_or(&folder))?;
    write_folder(&folder, &files)?;
    Ok(Some(folder))
}

// The Rust code of the app once more, of which the linker leaves in the extension what its widgets need.
pub(super) fn library(project: &Project, system: System, profile: &str) -> Result<PathBuf> {
    let toolchain = Toolchain {
        link_arguments: Vec::new(),
        ..system.toolchain(project)?
    };
    toolchain.build_for_release(project, Output::StaticLibrary, profile)
}

pub(super) fn explained(error: Error, project: &Project) -> Error {
    let is_without_widgets = format!("{error:#}").contains("aratu_draw_widget");
    if is_without_widgets {
        anyhow!(told_of_missing_code(&project.widgets))
    } else {
        error
    }
}

fn list_of(widgets: &[Widget]) -> String {
    let mut list = String::from("import SwiftUI\nimport WidgetKit\n\n");
    let mut names = String::new();
    for (index, widget) in widgets.iter().enumerate() {
        let texts = [&widget.name, &widget.title, &widget.about].map(|text| quoted(text));
        let sizes = widget.sizes.iter().map(|size| match size {
            Size::Small => ".systemSmall",
            Size::Medium => ".systemMedium",
            Size::Large => ".systemLarge",
        });
        let sizes: Vec<_> = sizes.collect();
        let arguments = format!("{}, [{}]", texts.join(", "), sizes.join(", "));
        let _ = write!(
            list,
            "struct Widget{index}: Widget {{\n    var body: some WidgetConfiguration {{\n        \
             drawn({arguments})\n    }}\n}}\n\n"
        );
        let _ = writeln!(names, "        Widget{index}()");
    }
    let _ = write!(
        list,
        "@main\nstruct All: WidgetBundle {{\n    var body: some Widget {{\n{names}    }}\n}}\n"
    );
    list
}

fn quoted(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", text.replace('\n', "\\n"))
}

fn information(group: &str) -> Dictionary {
    let mut kind = Dictionary::new();
    kind.insert("NSExtensionPointIdentifier".into(), KIND.into());
    let mut information = Dictionary::new();
    information.insert("NSExtension".into(), Value::Dictionary(kind));
    information.insert("MinimumOSVersion".into(), "17.0".into());
    information.insert(GROUP.into(), group.into());
    information
}

fn entitlements(group: &str) -> Dictionary {
    Dictionary::from_iter([(GROUPS.to_owned(), Value::Array(vec![group.into()]))])
}

fn xml(content: Dictionary) -> Result<String> {
    let mut written = Vec::new();
    Value::Dictionary(content).to_writer_xml(&mut written)?;
    Ok(String::from_utf8(written)?)
}

#[cfg(test)]
mod tests {
    use super::super::sdks::tests::Folder;
    use super::*;
    use crate::project::tests::project;
    use crate::widgets::tests::tide;

    #[test]
    fn the_extension_has_a_list_of_the_widgets_and_the_group_of_the_app() {
        let folder = Folder::new("widgets");
        let mut project = project("boats");
        project.target_directory = folder.0.join("target");
        assert_eq!(write_sources(&project).expect("none"), None);
        project.widgets = vec![Widget {
            title: "The \"next\" tide".into(),
            ..tide()
        }];
        let sources = write_sources(&project).expect("written").expect("one");
        let read = |file: &str| fs::read_to_string(sources.join(file)).expect("a file");
        let list = read("All.swift");
        assert!(
            list.contains(r#"drawn("tide", "The \"next\" tide", "When it comes, and how high", "#)
        );
        assert!(list.contains("[.systemSmall, .systemMedium])") && list.contains("Widget0()\n"));
        assert!(read("Info.plist").contains("<string>group.com.example.boats</string>"));
        assert!(read("Widgets.entitlements").contains(GROUPS));
    }
}
