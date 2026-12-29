//! The window that Android shows until the app has drawn something. Since Android 12 it has the icon of
//! the app, or the image of `launch`, in a circle.

use std::fs;
use std::path::Path;

use anyhow::Result;

use crate::cache::remake_folder;
use crate::launch::{Color, Launch, Picture};
use crate::project::Project;

pub(super) const THEME: &str = "@style/AratuLaunch";

const ANDROID: &str = "xmlns:android=\"http://schemas.android.com/apk/res/android\"";
// The system draws an icon in a small square, and enlarges what is in its circle.
const SIDE_OF_AN_ICON: f32 = 288.0;
const RADIUS_OF_THE_CIRCLE: f32 = 96.0;
const DENSITY: f32 = 4.0;

pub(super) fn write(project: &Project, directory: &Path) -> Result<()> {
    let launch = &project.launch;
    let files: Vec<_> = launch.files().collect();
    remake_folder(directory, &launch.stamp(), &files, || {
        for (color, night) in launch.backgrounds.iter().zip(["", "-night"]) {
            write_values(directory, &format!("values{night}"), &color_of(*color))?;
        }
        let window = ("windowBackground", "@drawable/aratu_launch");
        write_values(directory, "values", &style(&[window]))?;
        let mut items = vec![
            ("windowBackground", "@color/aratu_launch"),
            ("windowSplashScreenBackground", "@color/aratu_launch"),
        ];
        if launch.images[0].is_none() {
            write_values(directory, "values-v31", &style(&items))?;
            return write_drawings(launch, directory);
        }
        items.push((
            "windowSplashScreenAnimatedIcon",
            "@drawable/aratu_launch_icon",
        ));
        write_values(directory, "values-v31", &style(&items))?;
        items.push(("windowSplashScreenBehavior", "icon_preferred"));
        write_values(directory, "values-v33", &style(&items))?;
        write_drawings(launch, directory)
    })
}

fn write_file(directory: &Path, folder: &str, name: &str, contents: &[u8]) -> Result<()> {
    let folder = directory.join(folder);
    fs::create_dir_all(&folder)?;
    Ok(fs::write(folder.join(name), contents)?)
}

fn write_values(directory: &Path, folder: &str, values: &str) -> Result<()> {
    let name = if values.contains("<style") {
        "aratu_launch_style.xml"
    } else {
        "aratu_launch.xml"
    };
    let values = format!("<resources>\n{values}</resources>\n");
    write_file(directory, folder, name, values.as_bytes())
}

fn color_of(color: Color) -> String {
    let is_light = color.is_light();
    format!(
        "    <color name=\"aratu_launch\">{color}</color>\n    \
         <bool name=\"aratu_launch_is_light\">{is_light}</bool>\n"
    )
}

fn style(items: &[(&str, &str)]) -> String {
    let bars = ["windowLightStatusBar", "windowLightNavigationBar"];
    let bars = bars.map(|bar| (bar, "@bool/aratu_launch_is_light"));
    let items = items.iter().chain(&bars).map(|(name, value)| {
        let name = format!("android:{name}");
        format!("        <item name=\"{name}\">{value}</item>\n")
    });
    let items = items.collect::<Vec<_>>().concat();
    let parent = "@android:style/Theme.DeviceDefault.Light.NoActionBar";
    format!("    <style name=\"AratuLaunch\" parent=\"{parent}\">\n{items}    </style>\n")
}

fn write_drawings(launch: &Launch, directory: &Path) -> Result<()> {
    let mut layers = "    <item android:drawable=\"@color/aratu_launch\" />\n".to_owned();
    for (image, night) in launch.images.iter().zip(["", "-night"]) {
        let Some(source) = image else { continue };
        let picture = Picture::read(source)?;
        let png = picture.at(DENSITY)?;
        let folder = format!("drawable{night}-xxxhdpi");
        write_file(directory, &folder, "aratu_launch_image.png", &png)?;
        let half = picture.points[0].hypot(picture.points[1]) / 2.0;
        let in_circle = (RADIUS_OF_THE_CIRCLE / half).min(1.0);
        let folder = format!("drawable{night}");
        let icon = as_an_icon(picture.points.map(|side| side * in_circle));
        write_file(directory, &folder, "aratu_launch_icon.xml", icon.as_bytes())?;
        if night.is_empty() {
            layers.push_str(&layer(picture.points));
        }
    }
    let window = format!("<layer-list {ANDROID}>\n{layers}</layer-list>\n");
    write_file(directory, "drawable", "aratu_launch.xml", window.as_bytes())
}

fn as_an_icon(points: [f32; 2]) -> String {
    let [across, down] = points.map(|side| (1.0 - side / SIDE_OF_AN_ICON) * 50.0);
    format!(
        "<inset {ANDROID} android:drawable=\"@drawable/aratu_launch_image\"\n    \
         android:insetLeft=\"{across:.2}%\" android:insetRight=\"{across:.2}%\"\n    \
         android:insetTop=\"{down:.2}%\" android:insetBottom=\"{down:.2}%\" />\n"
    )
}

fn layer([width, height]: [f32; 2]) -> String {
    format!(
        "    <item android:drawable=\"@drawable/aratu_launch_image\" android:gravity=\"center\" \
         android:width=\"{width:.1}dp\" android:height=\"{height:.1}dp\" />\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::project;

    #[test]
    fn the_window_has_the_colors_of_the_app_and_its_image_in_the_circle() {
        let folder = std::env::temp_dir().join(format!("aratu-window-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let logo = folder.join("logo.svg");
        fs::write(
            &logo,
            "<svg viewBox='0 0 240 70'><path d='M0 0h9v9H0z'/></svg>",
        )
        .expect("room");
        let mut project = project("shopping-list");
        let (teal, night) = ([0x0f, 0x76, 0x6e], [0x10, 0x10, 0x14]);
        project.launch = Launch {
            backgrounds: [teal, night].map(Color::from),
            images: [Some(logo), None],
        };
        let made = folder.join("launch");
        write(&project, &made).expect("room");
        let read = |file: &str| fs::read_to_string(made.join(file)).expect(file);
        assert!(read("values/aratu_launch.xml").contains(">#0f766e<"));
        assert!(read("values-night/aratu_launch.xml").contains(">#101014<"));
        assert!(read("values/aratu_launch.xml").contains("is_light\">false<"));
        let since_12 = read("values-v31/aratu_launch_style.xml");
        assert!(since_12.contains("windowSplashScreenAnimatedIcon"));
        assert!(read("drawable/aratu_launch.xml").contains("android:width=\"240.0dp\""));
        let in_circle = read("drawable/aratu_launch_icon.xml");
        assert!(
            in_circle.contains("android:insetLeft=\"18.00%\""),
            "{in_circle}"
        );
        assert!(
            in_circle.contains("android:insetTop=\"40.67%\""),
            "{in_circle}"
        );
        assert!(
            made.join("drawable-xxxhdpi/aratu_launch_image.png")
                .exists()
        );

        project.launch = Launch::default();
        write(&project, &made).expect("room");
        assert!(
            !read("values-v31/aratu_launch_style.xml").contains("AnimatedIcon"),
            "the icon"
        );
        assert!(read("values-night/aratu_launch.xml").contains(">#000000<"));
        assert!(!made.join("drawable-xxxhdpi").exists());
        fs::remove_dir_all(folder).expect("removed");
    }
}
