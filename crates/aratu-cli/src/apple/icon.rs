//! The icon of a bundle, compiled by the tools of the system.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::Result;
use plist::Dictionary;

use crate::cache::{files_in, remake};
use crate::command::run;
use crate::icon::Icon;

use super::{OLDEST_IOS, System};

const ICON_SET: &str = r#"{
  "images": [
    { "filename": "icon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024" }
  ],
  "info": { "author": "xcode", "version": 1 }
}"#;

pub(super) fn add_to_bundle(
    source: &Path,
    system: System,
    work: &Path,
    resources: &Path,
    info: &mut Dictionary,
) -> Result<()> {
    let compiled = work.join("compiled");
    fs::create_dir_all(&compiled)?;
    fs::create_dir_all(resources)?;
    remake(&work.join("source.txt"), &[source.to_owned()], || {
        let icon = Icon::read(source)?;
        if system.is_ios() {
            compile_catalog(&icon, system, work, &compiled)
        } else {
            compile_icns(&icon, work, &compiled)
        }
    })?;
    if system.is_ios() {
        info.extend(plist::from_file::<_, Dictionary>(work.join("info.plist"))?);
    } else {
        info.insert("CFBundleIconFile".into(), "icon".into());
    }
    for file in files_in(&compiled)? {
        fs::copy(&file, resources.join(file.file_name().unwrap_or_default()))?;
    }
    Ok(())
}

fn compile_catalog(icon: &Icon, system: System, work: &Path, compiled: &Path) -> Result<()> {
    let platform = if system == System::Phone {
        "iphoneos"
    } else {
        "iphonesimulator"
    };
    let catalog = work.join("Assets.xcassets");
    let set = catalog.join("AppIcon.appiconset");
    fs::create_dir_all(&set)?;
    fs::write(set.join("Contents.json"), ICON_SET)?;
    fs::write(set.join("icon.png"), icon.for_ios(1024)?)?;
    let mut compile = Command::new("xcrun");
    compile.arg("actool").arg(&catalog);
    compile.args(["--app-icon", "AppIcon", "--platform", platform]);
    compile.args(["--target-device", "iphone", "--target-device", "ipad"]);
    compile.args(["--minimum-deployment-target", OLDEST_IOS, "--compile"]);
    compile.arg(compiled).arg("--output-partial-info-plist");
    run(compile.arg(work.join("info.plist"))).map(drop)
}

fn compile_icns(icon: &Icon, work: &Path, compiled: &Path) -> Result<()> {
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
