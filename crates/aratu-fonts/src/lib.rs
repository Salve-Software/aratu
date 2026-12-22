//! Fonts before one is read: the files they are in, and what the platform does for text.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_scene::Image;
use memmap2::Mmap;

pub use aratu_vector::Step;

/// Which font of a file, as one may hold many: by its place, or by its PostScript name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Which {
    Index(u32),
    Name(String),
}

/// A font as a platform tells it: its file, which one of those in it, and where along its axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub file: PathBuf,
    pub which: Which,
    pub axes: Vec<([u8; 4], f32)>,
}

impl From<PathBuf> for Source {
    /// The first font of a file, as it is with nothing asked of its axes.
    fn from(file: PathBuf) -> Self {
        Self {
            file,
            which: Which::Index(0),
            axes: Vec::new(),
        }
    }
}

/// Names the fonts for a text in a weight, upright or italic and at a size in points, if that is
/// told: the ones the platform falls back to, in the order they are needed.
pub type Locate = fn(&str, u16, bool, Option<f32>) -> Vec<Source>;

/// Tells the outline of a glyph, in ems from the pen with y going up; `false` when it has none.
pub type Outline = fn(&Source, u16, &mut dyn FnMut(Step)) -> bool;

/// Draws a color glyph at a size in pixels, and tells its left and its top from the pen.
pub type Paint = fn(&Source, u16, f32) -> Option<(Image, [i32; 2])>;

/// Tells how large the platform draws its emoji in text of a size, and how far under the baseline.
pub type Emoji = fn(f32) -> [f32; 2];

/// Tells where along its axis of weights the platform sets its interface font for a weight.
pub type Weigh = fn(u16) -> f32;

/// Names the system's font of a design, in a weight, upright or italic, at a size if that is told.
pub type Designed = fn(Design, u16, bool, Option<f32>) -> Option<Source>;

/// What a platform does for text beyond reading fonts, each part a function or nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform {
    pub weigh: Option<Weigh>,
    pub locate: Option<Locate>,
    pub outline: Option<Outline>,
    pub paint: Option<Paint>,
    pub emoji: Option<Emoji>,
    pub designed: Option<Designed>,
    pub installed: Option<fn() -> Vec<PathBuf>>,
}

/// What a font of the system beside that of its interface is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Design {
    Monospaced,
    Serif,
    Rounded,
}

/// Fonts that are alike but for their weight, their slant or their width: ones an app brings, a file
/// that varies in those or one for each there is, or the system's of a design.
#[derive(Debug)]
pub struct FontFamily {
    files: &'static [&'static [u8]],
    design: Option<Design>,
}

impl FontFamily {
    /// The system's font for code and for columns; the interface font where there is none.
    pub const MONOSPACED: Self = Self::designed(Design::Monospaced);
    /// The system's font for long texts; the interface font where there is none.
    pub const SERIF: Self = Self::designed(Design::Serif);
    /// The system's font with round ends; the interface font where there is none.
    pub const ROUNDED: Self = Self::designed(Design::Rounded);

    /// Takes the files as `include_bytes!` has them.
    pub const fn new(files: &'static [&'static [u8]]) -> Self {
        Self {
            files,
            design: None,
        }
    }

    const fn designed(design: Design) -> Self {
        Self {
            files: &[],
            design: Some(design),
        }
    }

    pub fn files(&self) -> &'static [&'static [u8]] {
        self.files
    }

    pub fn design(&self) -> Option<Design> {
        self.design
    }
}

impl PartialEq for FontFamily {
    /// Whether it is the same one, whatever it has.
    fn eq(&self, other: &Self) -> bool {
        match (self.design, other.design) {
            (None, None) => std::ptr::eq(self.files, other.files),
            (one, other) => one == other,
        }
    }
}

/// The bytes of a file, from wherever they are.
pub type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// Maps a file in memory, whose pages come from the disk as they are read and go when room is short.
#[expect(unsafe_code, reason = "a file is mapped by the system alone")]
pub fn map(file: &Path) -> io::Result<Bytes> {
    let file = File::open(file)?;
    // SAFETY: what is mapped must not change while it is. Font files are never written in place:
    // the systems keep theirs where nobody can, and an update puts another file there.
    let bytes = unsafe { Mmap::map(&file) }?;
    Ok(Arc::new(bytes))
}

/// Where systems keep their interface font, upright and italic; the same file when it is both.
const INTERFACE: [[&str; 2]; 6] = [
    [
        "/System/Library/Fonts/SFNS.ttf",
        "/System/Library/Fonts/SFNSItalic.ttf",
    ],
    [
        "/System/Library/Fonts/Core/SFUI.ttf",
        "/System/Library/Fonts/Core/SFUIItalic.ttf",
    ],
    [
        "/System/Library/Fonts/CoreUI/SFUI.ttf",
        "/System/Library/Fonts/CoreUI/SFUIItalic.ttf",
    ],
    [
        "/system/fonts/Roboto-Regular.ttf",
        "/system/fonts/Roboto-Regular.ttf",
    ],
    [
        "C:\\Windows\\Fonts\\SegUIVar.ttf",
        "C:\\Windows\\Fonts\\segoeuii.ttf",
    ],
    [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\segoeuii.ttf",
    ],
];

/// What desktops name the file of their interface font, from the more to the less wanted.
const NAMES: [[&str; 2]; 7] = [
    ["AdwaitaSans-Regular.ttf", "AdwaitaSans-Italic.ttf"],
    ["Cantarell-VF.otf", "Cantarell-VF.otf"],
    ["Ubuntu[wdth,wght].ttf", "Ubuntu-Italic[wdth,wght].ttf"],
    ["NotoSans[wght].ttf", "NotoSans-Italic[wght].ttf"],
    ["NotoSans-Regular.ttf", "NotoSans-Italic.ttf"],
    ["DejaVuSans.ttf", "DejaVuSans-Oblique.ttf"],
    ["LiberationSans-Regular.ttf", "LiberationSans-Italic.ttf"],
];

/// The files of the interface font, upright and italic, or of any font there is; `None` with none.
pub fn interface() -> Option<[PathBuf; 2]> {
    let known = INTERFACE.map(|files| files.map(Path::new));
    if let Some(files) = known.iter().find(|[upright, _]| upright.exists()) {
        return Some(files.map(Path::to_path_buf));
    }
    if cfg!(any(target_vendor = "apple", target_os = "android")) {
        return None;
    }
    let installed = installed();
    let find = |name: &str| installed.iter().find(|file| file.ends_with(name)).cloned();
    let named = NAMES.iter().find_map(|[upright, italic]| {
        let upright = find(upright)?;
        let italic = find(italic).unwrap_or_else(|| upright.clone());
        Some([upright, italic])
    });
    named.or_else(|| installed.first().map(|file| [file.clone(), file.clone()]))
}

/// The folders systems and people keep fonts in, a leading `~` for the person's own.
const FOLDERS: &[&str] = if cfg!(target_os = "macos") {
    &["/System/Library/Fonts", "/Library/Fonts", "~/Library/Fonts"]
} else if cfg!(windows) {
    &[
        "C:\\Windows\\Fonts",
        "~/AppData/Local/Microsoft/Windows/Fonts",
    ]
} else {
    &[
        "/usr/share/fonts",
        "/usr/local/share/fonts",
        "~/.local/share/fonts",
        "~/.fonts",
    ]
};

/// Every font file of the system and of the person, in the order of their paths.
pub fn installed() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for folder in FOLDERS {
        match folder.strip_prefix("~/") {
            Some(own) => {
                if let Some(home) = std::env::home_dir() {
                    gather(&home.join(own), &mut files);
                }
            }
            None => gather(Path::new(folder), &mut files),
        }
    }
    files
}

/// Adds the font files of a folder and of those in it.
fn gather(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort_unstable();
    for entry in entries {
        let kind = entry.extension().and_then(|kind| kind.to_str());
        match kind.map(str::to_ascii_lowercase).as_deref() {
            Some("ttf" | "ttc" | "otf" | "otc") => files.push(entry),
            _ if entry.is_dir() => gather(&entry, files),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_as_it_is_in_memory() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
        let bytes = map(&here).expect("this file");
        let read = fs::read(&here).expect("this file");
        assert_eq!((*bytes).as_ref(), read);
        assert!(map(Path::new("/nonexistent/aratu.ttf")).is_err());
    }

    #[test]
    fn a_folder_gives_the_fonts_in_it_and_below_in_order() {
        let folder = std::env::temp_dir().join(format!("aratu-fonts-{}", std::process::id()));
        fs::create_dir_all(folder.join("b")).expect("a folder of its own");
        for name in ["c.TTC", "a.ttf", "b/d.otf", "notes.txt"] {
            fs::write(folder.join(name), "").expect("a file");
        }
        let mut found = Vec::new();
        gather(&folder, &mut found);
        fs::remove_dir_all(&folder).expect("nothing else uses it");
        assert_eq!(
            found,
            ["a.ttf", "b/d.otf", "c.TTC"].map(|name| folder.join(name))
        );
    }

    #[cfg(any(target_vendor = "apple", target_os = "android"))]
    #[test]
    fn the_interface_font_is_upright_and_italic() {
        let [upright, italic] = interface().expect("the system's own");
        assert!(upright.exists() && italic.exists());
    }
}
