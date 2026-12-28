use std::process::Command;

use super::*;
use crate::apple::privacy;
use crate::command::run;
use crate::project::tests::project;

const COUNTER: &str = "#import <CoreLocation/CoreLocation.h>\n\
    @interface Counter : NSObject\n@end\n\
    @implementation Counter\n- (id)place { return [CLLocationManager new]; }\n@end\n";
const PLACE: &str = "ios-arm64_x86_64-simulator";

pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new(name: &str) -> Self {
        let folder = format!("aratu-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        fs::create_dir_all(&folder).expect("a folder");
        Self(folder)
    }

    pub(crate) fn write(&self, file: &str, text: &str) -> PathBuf {
        let file = self.0.join(file);
        let around = file.parent().expect("a folder around it");
        fs::create_dir_all(around).expect("a folder");
        fs::write(&file, text).expect("room on the disk");
        file
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn plist(inside: &str) -> String {
    format!("<plist version=\"1.0\"><dict>{inside}</dict></plist>")
}

pub(crate) fn tool(name: &str, arguments: &[&str]) -> String {
    let mut tool = Command::new("xcrun");
    run(tool.arg(name).args(arguments)).expect("the tools of Xcode")
}

// A framework for simulators of both processors, as makers publish them.
fn publish(folder: &Folder, sdk: &str, source: &str, is_dynamic: bool) {
    let name = name_of(Path::new(sdk));
    let framework = format!("{sdk}/{PLACE}/{name}.framework");
    let source = folder.write(&format!("{framework}/Headers/code.m"), source);
    let source = source.display().to_string();
    let parts = ["arm64", "x86_64"].map(|architecture| {
        let part = source.replace("code.m", architecture);
        let target = format!("{architecture}-apple-ios16.0-simulator");
        let place = format!("-Wl,-install_name,@rpath/{name}.framework/{name}");
        let kind = if is_dynamic {
            &["-dynamiclib", &place][..]
        } else {
            &["-c", "-fno-autolink"]
        };
        let compile = ["-w", "-target", &target, &source, "-o", &part];
        let compile = [&["--sdk", "iphonesimulator", "clang"], kind, &compile].concat();
        run(Command::new("xcrun").args(compile)).expect("it compiles");
        if !is_dynamic {
            tool("libtool", &["-static", "-o", &part, &part]);
        }
        part
    });
    let binary = folder.0.join(format!("{framework}/{name}"));
    let binary = binary.display().to_string();
    tool(
        "lipo",
        &["-create", &parts[0], &parts[1], "-output", &binary],
    );
    let tracks = plist("<key>NSPrivacyTracking</key><true/>");
    folder.write(&format!("{framework}/{}", privacy::FILE), &tracks);
    let contents = format!(
        "<key>AvailableLibraries</key><array><dict>\
         <key>LibraryIdentifier</key><string>{PLACE}</string>\
         <key>LibraryPath</key><string>{name}.framework</string>\
         <key>SupportedArchitectures</key><array><string>arm64</string><string>x86_64</string></array>\
         <key>SupportedPlatform</key><string>ios</string>\
         <key>SupportedPlatformVariant</key><string>simulator</string></dict></array>"
    );
    folder.write(&format!("{sdk}/Info.plist"), &plist(&contents));
}

#[test]
fn an_app_has_the_frameworks_of_others_for_its_system_and_no_more() {
    if !cfg!(target_os = "macos") {
        return;
    }
    let folder = Folder::new("sdks");
    publish(
        &folder,
        "Greeter.xcframework",
        "int greet(void) { return 1; }",
        true,
    );
    publish(&folder, "Counters/Counter.xcframework", COUNTER, false);
    let rest = "int counted(void) { return 2; }";
    publish(&folder, "Counters/More/Rest.xcframework", rest, false);
    let own = "int counted(void); int told(void) { return counted(); }";
    folder.write("Own/Own.m", own);
    folder.write("Own/words.txt", "Hello");

    let mut project = project("shopping-list");
    project.target_directory = folder.0.join("target");
    let entries = ["Own", "Greeter.xcframework", "Counters"];
    project.embedded.frameworks = entries.map(|entry| folder.0.join(entry)).to_vec();
    let sdks = Sdks::prepare(&project, System::Simulator).expect("three frameworks");
    let app = folder.0.join("App.app");
    sdks.add_to(&app).expect("room on the disk");

    let place = |file: &str| app.join("Frameworks").join(file).display().to_string();
    let one = System::Simulator.architecture();
    for (name, function) in [
        ("Greeter", "_greet"),
        ("Counters", "_counted"),
        ("Own", "_told"),
    ] {
        let framework = place(&format!("{name}.framework"));
        let binary = format!("{framework}/{name}");
        assert_eq!(tool("lipo", &["-archs", &binary]).trim(), one);
        assert!(tool("nm", &["-gU", &binary]).contains(function), "{name}");
        tool("codesign", &["--verify", "--strict", &framework]);
        assert!(!Path::new(&framework).join("Headers").exists());
        let is_of_others = Path::new(&framework).join(privacy::FILE).exists();
        assert_eq!(is_of_others, name != "Own");
    }
    let needed = |name: &str| {
        tool(
            "otool",
            &["-L", &place(&format!("{name}.framework/{name}"))],
        )
    };
    let of_parts = needed("Counters");
    assert!(
        of_parts.contains("CoreLocation.framework"),
        "nobody said so"
    );
    assert!(!of_parts.contains("MapKit.framework"), "{of_parts}");
    let of_own = needed("Own");
    assert!(of_own.contains("@rpath/Counters.framework") && !of_own.contains("Greeter"));
    assert!(Path::new(&place("Own.framework/words.txt")).exists());
    assert!(
        sdks.link_arguments()
            .concat()
            .contains("@executable_path/Frameworks")
    );

    let refused = Sdks::prepare(&project, System::Phone).err();
    let refused = format!("{:#}", refused.expect("no such slice"));
    assert!(
        refused.contains("has nothing for the arm64 of iphoneos"),
        "{refused}"
    );
    project.embedded.frameworks.swap_remove(0);
    let again = project.embedded.frameworks.clone();
    project.embedded.frameworks.extend(again);
    let refused = Sdks::prepare(&project, System::Simulator).err();
    assert!(
        refused
            .expect("a name twice")
            .to_string()
            .contains("are named")
    );
}

#[test]
fn an_app_without_frameworks_is_linked_as_before() {
    let folder = Folder::new("no-sdks");
    let mut project = project("shopping-list");
    project.target_directory = folder.0.join("target");
    let sdks = Sdks::prepare(&project, System::Simulator).expect("nothing to do");
    assert!(sdks.link_arguments().is_empty());
    assert!(!project.target_directory.exists());
    drop(sdks);
    folder.write("empty/words.txt", "Hello");
    for (entry, reason) in [
        ("nowhere", "No such file"),
        ("empty", "has no `.xcframework`"),
    ] {
        project.embedded.frameworks = vec![folder.0.join(entry)];
        let refused = Sdks::prepare(&project, System::Simulator).err();
        let told = format!("{:#}", refused.expect("no framework"));
        let whose = "is in `frameworks` of [package.metadata.aratu.ios]";
        assert!(told.contains(whose) && told.contains(reason), "{told}");
    }
}
