//! An extension of an app: a small program in Swift or Objective-C that the system runs by itself, as for
//! a notification that came or a widget. It is a folder with its sources and an `Info.plist`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use plist::{Dictionary, Value};

use super::code::{Code, Kind, is_of_kind, module_of, split_names};
use super::sdks::{Sdks, copy};
use super::variables::fill;
use super::{OLDEST_IOS, System, entitlements, keep_symbols, libraries, signing, widgets};
use crate::cache::{files_in, remake_folder};
use crate::project::Project;

const INFORMATION: &str = "Info.plist";
const OLDEST: &str = "MinimumOSVersion";
const IDENTIFIER: &str = "CFBundleIdentifier";
const PLACES: [&str; 2] = ["PlugIns", "Extensions"];

struct Extension<'a> {
    project: &'a Project,
    system: System,
    folder: &'a Path,
    name: String,
    files: Vec<PathBuf>,
    library: Option<PathBuf>,
}

pub(super) fn add_all(
    project: &Project,
    (system, profile): (System, &str),
    sdks: &Sdks,
    app: &Path,
) -> Result<()> {
    for folder in &project.embedded.extensions {
        Extension::of(project, system, folder)?.add_to(app, sdks)?;
    }
    if let Some(folder) = widgets::write_sources(project)? {
        let extension = Extension {
            library: Some(widgets::library(project, system, profile)?),
            ..Extension::of(project, system, &folder)?
        };
        extension.add_to(app, sdks)?;
    }
    Ok(())
}

pub(super) fn all_in(app: &Path) -> Result<Vec<PathBuf>> {
    let all = PLACES.map(|place| signing::inside(app, place));
    let all: Result<Vec<_>> = all.into_iter().collect();
    Ok(all?.concat())
}

pub(super) fn identifier_in(made: &Path) -> Result<String> {
    let information: Dictionary = plist::from_file(made.join(INFORMATION))?;
    Ok(text_of(&information, IDENTIFIER).to_owned())
}

pub(super) fn entitlements_of(project: &Project, made: &Path) -> Result<Vec<PathBuf>> {
    let own = widgets::folder(project);
    let mut folders = project.embedded.extensions.iter().chain(&own);
    let folder = folders.find(|folder| folder.file_name() == made.file_stem());
    let mut files = folder.map_or_else(|| Ok(Vec::new()), |folder| files_in(folder))?;
    files.retain(|file| is_of_kind(file, "entitlements"));
    Ok(files)
}

impl<'a> Extension<'a> {
    fn of(project: &'a Project, system: System, folder: &'a Path) -> Result<Self> {
        let files = files_in(folder).with_context(|| {
            let folder = folder.display();
            format!("{folder} is in `extensions` of [package.metadata.aratu.ios]")
        })?;
        let name = folder.file_name().context("an extension has a name")?;
        Ok(Self {
            project,
            system,
            folder,
            name: name.to_string_lossy().into_owned(),
            files,
            library: None,
        })
    }

    fn add_to(&self, app: &Path, sdks: &Sdks) -> Result<()> {
        let made = self.build(sdks);
        let made = made.with_context(|| format!("the extension {}", self.name))?;
        let information: Dictionary = plist::from_file(made.join(INFORMATION))?;
        let is_of_extension_kit = information.contains_key("EXAppExtensionAttributes");
        let place = app.join(PLACES[usize::from(is_of_extension_kit)]);
        let place = place.join(made.file_name().unwrap_or_default());
        copy(&files_in(&made)?, &made, &place)?;
        if self.library.is_some() {
            let around = app.parent().unwrap_or(app);
            keep_symbols(self.project, &self.names_in(&self.work()), around)?;
        }
        Ok(())
    }

    fn work(&self) -> PathBuf {
        let work = self.project.target_directory.join("extensions");
        work.join(&self.project.package).join(self.system.sdk())
    }

    fn names_in(&self, work: &Path) -> PathBuf {
        work.join(format!("{}.dSYM", self.name))
    }

    fn build(&self, sdks: &Sdks) -> Result<PathBuf> {
        let work = self.work();
        let made = work.join(format!("{}.appex", self.name));
        let mut inputs = self.files.clone();
        inputs.extend(sdks.records());
        inputs.extend(self.library.clone());
        remake_folder(&made, &self.project.stamp(), &inputs, || {
            self.make(&work, &made, sdks)?;
            match self.system {
                System::Simulator => signing::sign_by_name(&made),
                System::Phone | System::Mac => Ok(()),
            }
        })?;
        Ok(made)
    }

    fn make(&self, work: &Path, made: &Path, sdks: &Sdks) -> Result<()> {
        let mut information = self.information()?;
        let oldest = text_of(&information, OLDEST).to_owned();
        let code = Code {
            system: self.system,
            kind: Kind::Extension,
            name: &self.name,
            oldest: &oldest,
        };
        let mut arguments = sdks.search_paths();
        let mut objects = code.compile(&self.files, &arguments, work)?;
        arguments.extend(["-e", "_NSExtensionMain"].map(String::from));
        if let Some(library) = &self.library {
            objects.push(library.clone());
            arguments.push("-dead_strip_dylibs".to_owned());
            arguments.extend(libraries::all_of_the_system(self.system)?);
        }
        for folder in ["Frameworks", "../../Frameworks"] {
            let folder = format!("@executable_path/{folder}");
            arguments.extend(["-rpath".to_owned(), folder]);
        }
        if self.system == System::Simulator {
            let identifier = text_of(&information, IDENTIFIER);
            let files = self
                .files
                .iter()
                .filter(|file| is_of_kind(file, "entitlements"));
            let asked = entitlements::of(files, "", identifier)?;
            arguments.extend(entitlements::link_arguments(work, asked)?);
        }
        let binary = made.join(&self.name);
        let linked = code.link(&objects, &arguments, &binary);
        linked.map_err(|error| widgets::explained(error, self.project))?;
        if self.library.is_some() {
            split_names(&binary, &self.names_in(work))?;
        }
        information.extend(code.add_resources(&self.files, self.folder, work, made)?);
        Value::Dictionary(information).to_file_xml(made.join(INFORMATION))?;
        Ok(())
    }

    fn information(&self) -> Result<Dictionary> {
        let file = self.folder.join(INFORMATION);
        let text = || file.display().to_string();
        let app = &self.project.identifiers.apple;
        let default = format!("{app}.{}", self.name);
        let version = self.project.version.to_string();
        let build = self.project.build_number().to_string();
        let values = [
            ("PRODUCT_NAME", self.name.as_str()),
            ("TARGET_NAME", &self.name),
            ("EXECUTABLE_NAME", &self.name),
            ("PRODUCT_MODULE_NAME", &module_of(&self.name)),
            ("PRODUCT_BUNDLE_IDENTIFIER", &default),
            ("PRODUCT_BUNDLE_PACKAGE_TYPE", "XPC!"),
            ("MARKETING_VERSION", &version),
            ("CURRENT_PROJECT_VERSION", &build),
            ("DEVELOPMENT_LANGUAGE", "en"),
            ("IPHONEOS_DEPLOYMENT_TARGET", OLDEST_IOS),
        ];
        let written = Value::from_file(&file).with_context(text)?;
        let written = fill(written, &values).with_context(text)?;
        let mut all = written.into_dictionary().with_context(text)?;
        for (key, value) in [
            ("CFBundleDevelopmentRegion", "en"),
            ("CFBundleDisplayName", &self.name),
            (IDENTIFIER, &default),
            ("CFBundleName", &self.name),
            (OLDEST, OLDEST_IOS),
        ] {
            if !all.contains_key(key) {
                all.insert(key.into(), value.into());
            }
        }
        for (key, value) in [
            ("CFBundleExecutable", self.name.as_str()),
            ("CFBundleInfoDictionaryVersion", "6.0"),
            ("CFBundlePackageType", "XPC!"),
            ("CFBundleShortVersionString", &version),
            ("CFBundleVersion", &build),
        ] {
            all.insert(key.into(), value.into());
        }
        let platforms = Value::Array(vec![self.system.platform().into()]);
        all.insert("CFBundleSupportedPlatforms".into(), platforms);
        if !all.contains_key("UIDeviceFamily") {
            all.insert(
                "UIDeviceFamily".into(),
                Value::Array(vec![1.into(), 2.into()]),
            );
        }
        let own = text_of(&all, IDENTIFIER);
        if !own.starts_with(&format!("{app}.")) {
            bail!(
                "{}: {own:?} has to begin with {app:?}, as the app is",
                text()
            );
        }
        Ok(all)
    }
}

fn text_of<'a>(information: &'a Dictionary, key: &str) -> &'a str {
    let text = information.get(key).and_then(Value::as_string);
    text.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::sdks::tests::{Folder, plist, tool};
    use super::*;
    use crate::project::tests::project;

    const SERVICE: &str = "@import UserNotifications;\n\
        @interface Service : UNNotificationServiceExtension\n@end\n\
        @implementation Service\n@end\n";

    fn extension(more: &str) -> (Folder, Project) {
        let folder = Folder::new(&format!("extension-{}", more.len()));
        let kind = "<key>NSExtension</key><dict><key>NSExtensionPrincipalClass</key>\
            <string>$(PRODUCT_MODULE_NAME).Service</string></dict>";
        folder.write("Push-Service/Info.plist", &plist(&format!("{kind}{more}")));
        folder.write("Push-Service/Service.m", SERVICE);
        folder.write("Push-Service/sound.caf", "a sound");
        let group = "<key>com.apple.security.application-groups</key><array><string>group.a</string></array>";
        folder.write("Push-Service/Push.entitlements", &plist(group));
        let mut project = project("shopping-list");
        project.target_directory = folder.0.join("target");
        project.embedded.extensions = vec![folder.0.join("Push-Service")];
        (folder, project)
    }

    #[test]
    fn a_folder_with_its_sources_is_an_extension_of_the_app() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let (folder, project) = extension("");
        let sdks = Sdks::prepare(&project, System::Simulator).expect("none");
        let app = folder.0.join("App.app");
        add_all(&project, (System::Simulator, "dev"), &sdks, &app).expect("an extension");
        let made = all_in(&app).expect("a folder");
        assert_eq!(made, [app.join("PlugIns/Push-Service.appex")]);
        assert_eq!(
            identifier_in(&made[0]).expect("told"),
            "com.example.shoppinglist.Push-Service"
        );
        let information: Dictionary = plist::from_file(made[0].join(INFORMATION)).expect("told");
        assert_eq!(text_of(&information, "CFBundleShortVersionString"), "1.2.3");
        let kind = information["NSExtension"]
            .as_dictionary()
            .expect("its kind");
        assert_eq!(
            text_of(kind, "NSExtensionPrincipalClass"),
            "Push_Service.Service"
        );

        let place = made[0].display().to_string();
        tool("codesign", &["--verify", "--strict", &place]);
        let binary = format!("{place}/Push-Service");
        assert!(tool("otool", &["-L", &binary]).contains("UserNotifications.framework"));
        assert!(tool("otool", &["-l", &binary]).contains("sectname __entitlements"));
        let shipped = files_in(&made[0]).expect("a folder");
        let shipped = shipped.iter().filter_map(|file| file.extension());
        assert_eq!(
            shipped.collect::<Vec<_>>(),
            ["plist", "caf"],
            "and no source"
        );
        let asked = entitlements_of(&project, &made[0]).expect("a folder");
        assert_eq!(asked, [folder.0.join("Push-Service/Push.entitlements")]);
    }

    #[test]
    fn an_extension_is_named_after_its_app() {
        let (_folder, project) =
            extension("<key>CFBundleIdentifier</key><string>org.boats.push</string>");
        let folder = &project.embedded.extensions[0];
        let extension = Extension::of(&project, System::Phone, folder).expect("a folder");
        let refused = extension
            .information()
            .expect_err("of another app")
            .to_string();
        assert!(refused.contains("org.boats.push") && refused.contains("com.example.shoppinglist"));
    }
}
