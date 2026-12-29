//! What a phone shows while an app opens, until the app has drawn something. Where its color is another
//! one than that of the app, the app opens with a flash.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use aratu_image::{Size, decode, size_of};
use serde::Deserialize;

use crate::icon::to_png;
use crate::output::warn;

const OF_THE_SYSTEM: [Color; 2] = [Color(0xff_ffff), Color(0x00_0000)];
const OF_THE_COMPONENTS: [Color; 2] = [Color(0xf5_f7f6), Color(0x0d_1211)];
const COMPONENTS: &str = "aratu-components";
const PIXELS_OF_A_POINT: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Color(u32);

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Settings {
    background: Option<Color>,
    dark_background: Option<Color>,
    image: Option<PathBuf>,
    dark_image: Option<PathBuf>,
}

// The first of each two is for a phone in light colors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Launch {
    pub(crate) backgrounds: [Color; 2],
    pub(crate) images: [Option<PathBuf>; 2],
}

pub(crate) struct Picture {
    bytes: Vec<u8>,
    pub(crate) points: [f32; 2],
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6);
        let number = digits.and_then(|digits| u32::from_str_radix(digits, 16).ok());
        let number = number.ok_or_else(|| format!("{text:?} is no color: write it as \"#0f766e\""));
        number.map(Self)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:06x}", self.0)
    }
}

impl From<[u8; 3]> for Color {
    fn from([red, green, blue]: [u8; 3]) -> Self {
        Self(u32::from_be_bytes([0, red, green, blue]))
    }
}

impl Color {
    pub(crate) fn channels(self) -> [u8; 3] {
        let [_, red, green, blue] = self.0.to_be_bytes();
        [red, green, blue]
    }

    pub(crate) fn is_light(self) -> bool {
        let [red, green, blue] = self.channels().map(u32::from);
        red * 299 + green * 587 + blue * 114 > 127_500
    }
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            backgrounds: OF_THE_SYSTEM,
            images: [None, None],
        }
    }
}

impl Launch {
    pub(crate) fn new(settings: Settings, package: &Path, dependencies: &BTreeSet<String>) -> Self {
        let has_components = dependencies.contains(COMPONENTS);
        let backgrounds = match (settings.background, settings.dark_background) {
            (None, None) if has_components => OF_THE_COMPONENTS,
            (light, dark) => {
                let light = light.unwrap_or(OF_THE_SYSTEM[0]);
                [
                    light,
                    dark.or(settings.background).unwrap_or(OF_THE_SYSTEM[1]),
                ]
            }
        };
        let images = [settings.image, settings.dark_image];
        Self {
            backgrounds,
            images: images.map(|image| Some(package.join(image?))),
        }
    }

    pub(crate) fn is_of_the_system(&self) -> bool {
        self.backgrounds == OF_THE_SYSTEM && self.images == [None, None]
    }

    pub(crate) fn stamp(&self) -> String {
        let [light, dark] = self.backgrounds;
        format!("{light} {dark} {:?}", self.images)
    }

    pub(crate) fn files(&self) -> impl Iterator<Item = PathBuf> {
        self.images.iter().flatten().cloned()
    }

    pub(crate) fn check(&self, of_the_app: [Color; 2]) {
        if let Some(problem) = self.problem_with(of_the_app) {
            warn("Launch", problem);
        }
    }

    fn problem_with(&self, of_the_app: [Color; 2]) -> Option<String> {
        if of_the_app == self.backgrounds {
            return None;
        }
        let name = |[light, dark]: [Color; 2]| {
            if light == dark {
                light.to_string()
            } else {
                format!("{light}, or {dark} on a dark phone")
            }
        };
        let [light, dark] = of_the_app;
        let settings = if light == dark {
            format!("background = \"{light}\"\n")
        } else {
            format!("background = \"{light}\"\ndark-background = \"{dark}\"\n")
        };
        Some(format!(
            "the app is {}. It opens on {}, with a flash. Without one, its Cargo.toml has:\n\n\
             [package.metadata.aratu.launch]\n{settings}",
            name(of_the_app),
            name(self.backgrounds)
        ))
    }
}

impl Picture {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let text = || {
            let path = path.display();
            format!("{path} is an image of [package.metadata.aratu.launch]: an SVG or a PNG")
        };
        let bytes = fs::read(path).with_context(text)?;
        let size = size_of(&bytes).with_context(text)?;
        let is_png = bytes.starts_with(b"\x89PNG");
        let points = if is_png {
            size.map(|side| side / PIXELS_OF_A_POINT)
        } else {
            size
        };
        decode(&bytes, Size::Whole, None).with_context(text)?;
        Ok(Self { bytes, points })
    }

    pub(crate) fn at(&self, scale: f32) -> Result<Vec<u8>> {
        let [width, height] = self
            .points
            .map(|side| (side * scale).round().max(1.0) as u32);
        let image = decode(&self.bytes, Size::Within(width, height), None)?;
        let pixels = image.pixels();
        let (texels, _) = pixels.as_chunks();
        to_png(texels, [image.width(), image.height()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(settings: serde_json::Value, dependencies: &[&str]) -> Launch {
        let settings = serde_json::from_value(settings).expect("valid settings");
        let dependencies = dependencies.iter().map(|name| (*name).into()).collect();
        Launch::new(settings, Path::new("app"), &dependencies)
    }

    #[test]
    fn an_app_that_says_nothing_opens_on_what_it_most_likely_shows() {
        let nothing = serde_json::json!({});
        assert!(launch(nothing.clone(), &["aratu"]).is_of_the_system());
        let with_components = launch(nothing, &["aratu", COMPONENTS]);
        assert_eq!(with_components.backgrounds, OF_THE_COMPONENTS);
        let theme = include_str!("../../aratu-components/src/theme.rs");
        for color in OF_THE_COMPONENTS {
            let written = format!("background: Rgba::hex(0x{:06x})", color.0);
            assert!(theme.contains(&written), "{written}");
        }
    }

    #[test]
    fn one_color_is_for_both_as_that_of_an_app_with_one_appearance_is() {
        let one = launch(
            serde_json::json!({ "background": "#0f766e" }),
            &[COMPONENTS],
        );
        assert_eq!(one.backgrounds, [Color(0x0f_766e); 2]);
        assert!(!one.backgrounds[0].is_light());
        let two = serde_json::json!({
            "background": "#ffffff", "dark-background": "#101014", "image": "logo.svg",
        });
        let two = launch(two, &[]);
        assert_eq!(
            two.backgrounds.map(|color| color.to_string()),
            ["#ffffff", "#101014"]
        );
        assert_eq!(two.images, [Some("app/logo.svg".into()), None]);
        for wrong in ["0f766e", "#fff", "#0f766eff", "teal"] {
            let settings = serde_json::json!({ "background": wrong });
            let refused = serde_json::from_value::<Settings>(settings)
                .err()
                .expect("no color");
            assert!(refused.to_string().contains("write it as"), "{refused}");
        }
    }

    #[test]
    fn an_app_that_opens_in_another_color_is_told_what_to_write() {
        let of_the_system = Launch::default();
        assert_eq!(of_the_system.problem_with(OF_THE_SYSTEM), None);
        let one = of_the_system.problem_with([Color(0x0f_766e); 2]);
        let one = one.expect("a flash");
        assert!(one.starts_with("the app is #0f766e. It opens on #ffffff, or #000000 on a dark"));
        assert!(
            one.ends_with(".launch]\nbackground = \"#0f766e\"\n"),
            "{one}"
        );
        let two = of_the_system.problem_with(OF_THE_COMPONENTS);
        let two = two.expect("a flash");
        assert!(two.ends_with("\ndark-background = \"#0d1211\"\n"), "{two}");
    }

    #[test]
    fn a_picture_has_the_size_of_its_drawing_or_a_third_of_its_pixels() {
        let folder = std::env::temp_dir().join(format!("aratu-launch-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let drawing = folder.join("logo.svg");
        fs::write(
            &drawing,
            "<svg viewBox='0 0 60 20'><path d='M0 0h60v20H0z'/></svg>",
        )
        .expect("room");
        let picture = Picture::read(&drawing).expect("an SVG");
        assert_eq!(picture.points, [60.0, 20.0]);
        let drawn = picture.at(3.0).expect("a PNG");
        assert_eq!(size_of(&drawn), Some([180.0, 60.0]));
        let photo = folder.join("logo.png");
        fs::write(&photo, drawn).expect("room");
        let picture = Picture::read(&photo).expect("a PNG");
        assert_eq!(picture.points, [60.0, 20.0]);
        assert_eq!(
            size_of(&picture.at(1.0).expect("a PNG")),
            Some([60.0, 20.0])
        );
        fs::write(&photo, "no picture").expect("room");
        assert!(Picture::read(&photo).is_err());
        fs::remove_dir_all(folder).expect("removed");
    }
}
