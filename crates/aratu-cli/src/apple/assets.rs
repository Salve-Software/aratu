//! What the system itself shows of an app: its icon, and a screen until the app has drawn one.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use plist::Dictionary;
use serde_json::json;

use crate::cache::{files_in, remake_folder};
use crate::command::run;
use crate::icon::Icon;
use crate::launch::{Color, Launch, Picture};
use crate::project::Project;

use super::{OLDEST_IOS, System, catalog};

const ICON_SET: &str = r#"{
  "images": [
    { "filename": "icon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024" }
  ],
  "info": { "author": "xcode", "version": 1 }
}"#;
const LAUNCH_SCREEN: &str = "UILaunchScreen";
const LAUNCH_COLOR: &str = "LaunchBackground";
const LAUNCH_IMAGE: &str = "LaunchImage";

pub(super) fn add_to_bundle(
    project: &Project,
    system: System,
    work: &Path,
    resources: &Path,
    info: &mut Dictionary,
) -> Result<()> {
    let launch =
        Some(&project.launch).filter(|launch| system.is_ios() && !launch.is_of_the_system());
    if project.icon.is_none() && launch.is_none() {
        return Ok(());
    }
    let compiled = work.join("compiled");
    let mut inputs: Vec<PathBuf> = project.icon.iter().cloned().collect();
    inputs.extend(launch.into_iter().flat_map(Launch::files));
    let told = launch.map(Launch::stamp).unwrap_or_default();
    remake_folder(&compiled, &told, &inputs, || {
        if system.is_ios() {
            compile_catalog(project.icon.as_deref(), launch, system, work, &compiled)
        } else {
            let mut icons = project.icon.iter();
            icons.try_for_each(|source| compile_icns(source, work, &compiled))
        }
    })?;
    if system.is_ios() {
        info.extend(plist::from_file::<_, Dictionary>(work.join("info.plist"))?);
    } else {
        info.insert("CFBundleIconFile".into(), "icon".into());
    }
    if let Some(launch) = launch
        && !project.ios_info.contains_key(LAUNCH_SCREEN)
    {
        add_information(launch, info);
    }
    fs::create_dir_all(resources)?;
    for file in files_in(&compiled)? {
        fs::copy(&file, resources.join(file.file_name().unwrap_or_default()))?;
    }
    Ok(())
}

fn add_information(launch: &Launch, info: &mut Dictionary) {
    let mut screen = Dictionary::new();
    screen.insert("UIColorName".into(), LAUNCH_COLOR.into());
    if launch.images[0].is_some() {
        screen.insert("UIImageName".into(), LAUNCH_IMAGE.into());
    }
    info.insert(LAUNCH_SCREEN.into(), screen.into());
    let bar = match launch.backgrounds.map(Color::is_light) {
        [true, true] => "UIStatusBarStyleDarkContent",
        [false, false] => "UIStatusBarStyleLightContent",
        [true, false] | [false, true] => return,
    };
    info.insert("UIStatusBarStyle".into(), bar.into());
}

fn compile_catalog(
    icon: Option<&Path>,
    launch: Option<&Launch>,
    system: System,
    work: &Path,
    compiled: &Path,
) -> Result<()> {
    let catalog = work.join("Assets.xcassets");
    if catalog.exists() {
        fs::remove_dir_all(&catalog)?;
    }
    fs::create_dir_all(&catalog)?;
    if let Some(source) = icon {
        let set = new_set(&catalog, "AppIcon.appiconset", ICON_SET)?;
        fs::write(set.join("icon.png"), Icon::read(source)?.for_ios(1024)?)?;
    }
    if let Some(launch) = launch {
        write_color(launch, &catalog)?;
        write_image(launch, &catalog)?;
    }
    let of_the_icon: &[&str] = match icon {
        Some(_) => &["--app-icon", "AppIcon"],
        None => &[],
    };
    catalog::compile(&[catalog], system, OLDEST_IOS, of_the_icon, work, compiled).map(drop)
}

fn new_set(catalog: &Path, name: &str, contents: &str) -> Result<PathBuf> {
    let set = catalog.join(name);
    fs::create_dir_all(&set)?;
    fs::write(set.join("Contents.json"), contents)?;
    Ok(set)
}

fn contents_of(kind: &str, entries: Vec<serde_json::Value>) -> String {
    json!({ kind: entries, "info": { "author": "xcode", "version": 1 } }).to_string()
}

fn for_appearance(mut entry: serde_json::Value, is_dark: bool) -> serde_json::Value {
    entry["idiom"] = "universal".into();
    if is_dark {
        entry["appearances"] = json!([{ "appearance": "luminosity", "value": "dark" }]);
    }
    entry
}

fn write_color(launch: &Launch, catalog: &Path) -> Result<()> {
    let entries = launch.backgrounds.iter().zip([false, true]);
    let entries = entries.map(|(color, is_dark)| {
        let [red, green, blue] = color.channels().map(|channel| format!("0x{channel:02X}"));
        let channels = json!({ "red": red, "green": green, "blue": blue, "alpha": "1.000" });
        let color = json!({ "color-space": "srgb", "components": channels });
        for_appearance(json!({ "color": color }), is_dark)
    });
    let contents = contents_of("colors", entries.collect());
    new_set(catalog, &format!("{LAUNCH_COLOR}.colorset"), &contents).map(drop)
}

fn write_image(launch: &Launch, catalog: &Path) -> Result<()> {
    let (mut entries, mut files) = (Vec::new(), Vec::new());
    for (image, is_dark) in launch.images.iter().zip([false, true]) {
        let Some(source) = image else { continue };
        let picture = Picture::read(source)?;
        for scale in 1..=3_u8 {
            let name = format!("{}@{scale}x.png", if is_dark { "dark" } else { "light" });
            let entry = json!({ "filename": name, "scale": format!("{scale}x") });
            entries.push(for_appearance(entry, is_dark));
            files.push((name, picture.at(scale.into())?));
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let contents = contents_of("images", entries);
    let set = new_set(catalog, &format!("{LAUNCH_IMAGE}.imageset"), &contents)?;
    for (name, png) in files {
        fs::write(set.join(name), png)?;
    }
    Ok(())
}

fn compile_icns(source: &Path, work: &Path, compiled: &Path) -> Result<()> {
    let icon = Icon::read(source)?;
    let set = work.join("icon.iconset");
    fs::create_dir_all(&set)?;
    for points in [16, 32, 128, 256, 512] {
        let name = format!("icon_{points}x{points}");
        fs::write(set.join(format!("{name}.png")), icon.for_macos(points)?)?;
        let double = icon.for_macos(points * 2)?;
        fs::write(set.join(format!("{name}@2x.png")), double)?;
    }
    let mut convert = Command::new("iconutil");
    convert.args(["-c", "icns"]).arg(set).arg("-o");
    run(convert.arg(compiled.join("icon.icns"))).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apple::sdks::tests::Folder;
    use crate::project::tests::project;

    #[test]
    fn a_phone_shows_the_color_and_the_image_of_the_app_before_its_first_screen() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let folder = Folder::new("assets");
        let logo = folder.write(
            "logo.svg",
            "<svg viewBox='0 0 60 20'><path d='M0 0h60v20H0z'/></svg>",
        );
        let mut project = project("shopping-list");
        let teal = Color::from([0x0f, 0x76, 0x6e]);
        project.launch = Launch {
            backgrounds: [teal; 2],
            images: [Some(logo), None],
        };
        let (work, app) = (folder.0.join("work"), folder.0.join("App.app"));
        let mut info = Dictionary::new();
        add_to_bundle(&project, System::Simulator, &work, &app, &mut info).expect("compiled");
        let screen = info[LAUNCH_SCREEN].as_dictionary().expect("a screen");
        assert_eq!(screen["UIColorName"], LAUNCH_COLOR.into());
        assert_eq!(screen["UIImageName"], LAUNCH_IMAGE.into());
        assert_eq!(
            info["UIStatusBarStyle"],
            "UIStatusBarStyleLightContent".into()
        );
        let mut inspect = Command::new("xcrun");
        let compiled = inspect
            .args(["assetutil", "--info"])
            .arg(app.join("Assets.car"));
        let compiled = run(compiled).expect("a compiled catalog");
        for part in [LAUNCH_COLOR, LAUNCH_IMAGE, "\"PixelWidth\" : 180"] {
            assert!(compiled.contains(part), "{part} is not in {compiled}");
        }

        project.launch = Launch::default();
        let (work, app) = (folder.0.join("nothing"), folder.0.join("Other.app"));
        let mut info = Dictionary::new();
        info.insert(LAUNCH_SCREEN.into(), Dictionary::new().into());
        add_to_bundle(&project, System::Simulator, &work, &app, &mut info).expect("nothing to do");
        assert!(info.len() == 1 && !work.exists(), "as the system has it");
    }
}
