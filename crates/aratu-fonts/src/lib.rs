//! Font files on disk, and the text functions each platform provides.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_scene::Image;
use memmap2::Mmap;

pub use aratu_vector::PathCommand;

/// A font of a collection: by index or by PostScript name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FaceId {
    Index(u32),
    Name(String),
}

/// A font chosen by the platform: its file, its index and its variation axes.
#[derive(Clone, Debug, PartialEq)]
pub struct FontSource {
    pub file: PathBuf,
    pub face: FaceId,
    pub axes: Vec<([u8; 4], f32)>,
}

impl From<PathBuf> for FontSource {
    fn from(file: PathBuf) -> Self {
        Self {
            file,
            face: FaceId::Index(0),
            axes: Vec::new(),
        }
    }
}

/// Returns the fallback fonts for a text, given a weight, italic and an optional size in points.
pub type FindFallback = fn(&str, u16, bool, Option<f32>) -> Vec<FontSource>;

/// Emits the outline of a glyph, in ems with y up; returns `false` when it has none.
pub type Outline = fn(&FontSource, u16, &mut dyn FnMut(PathCommand)) -> bool;

/// Draws a color glyph at a size in pixels; returns the image and its offset from the pen.
pub type Paint = fn(&FontSource, u16, f32) -> Option<(Image, [i32; 2])>;

/// Returns the size of the platform's emoji in a text of a given size, and its offset below the
/// baseline.
pub type EmojiMetrics = fn(f32) -> [f32; 2];

/// What a platform makes of a font weight.
#[derive(Clone, Copy, Debug)]
pub struct Weights {
    /// Returns the value of the interface font's weight axis.
    pub axis: fn(u16) -> f32,
    /// Returns the weight for a user who wants heavier letters, given what to add.
    pub heavier: fn(u16, i16) -> u16,
}

/// Returns the system font of a design, given a weight, italic and an optional size.
pub type FindDesign = fn(Design, u16, bool, Option<f32>) -> Option<FontSource>;

/// Returns the byte offsets at which a text may be divided, in order.
pub type FindBreaks = fn(&str) -> Vec<usize>;

/// Draws an icon of the system by its name, as heavy as a font of a weight and size, where a
/// function puts it. Returns how much of each pixel it covers, in rows from the top.
pub type DrawSymbol = fn(&str, u16, f32, PlaceSymbol<'_>) -> Option<Vec<u8>>;

/// Returns the size of an icon of the system by its name, beside a font of a weight and size.
pub type MeasureSymbol = fn(&str, u16, f32) -> Option<[f32; 2]>;

/// Returns how many pixels to draw an icon in, from its size, and the two corners it goes between.
pub type PlaceSymbol<'a> = &'a mut dyn FnMut([f32; 2]) -> ([u32; 2], [[f32; 2]; 2]);

/// The text functions of a platform; each one is optional.
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform {
    /// If not given, no axis is set, and what a user adds to a weight is added.
    pub weights: Option<&'static Weights>,
    pub find_fallback: Option<FindFallback>,
    pub outline: Option<Outline>,
    pub paint: Option<Paint>,
    pub draw_symbol: Option<DrawSymbol>,
    pub measure_symbol: Option<MeasureSymbol>,
    pub emoji_metrics: Option<EmojiMetrics>,
    pub find_design: Option<FindDesign>,
    pub installed_fonts: Option<fn() -> Vec<PathBuf>>,
    /// Where lines may break. Only asked for languages written without spaces between words.
    pub line_breaks: Option<FindBreaks>,
    /// Where words begin and end. Asked for the same languages, Chinese and Japanese.
    pub word_breaks: Option<FindBreaks>,
    /// Whether a row is a number of whole pixels with room for all the fonts that a text uses. If
    /// not, it is as tall as the font that the text asks for.
    pub has_whole_pixel_rows: bool,
    /// The gamma in which the color of letters mixes with what is under them. It makes the edges of
    /// dark letters lighter, and those of light ones heavier.
    pub letter_gamma: Option<f32>,
}

/// Converts offsets in UTF-16, given in order, into offsets in bytes.
pub fn utf16_to_bytes(text: &str, offsets: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut letters = text.chars();
    let (mut units, mut bytes) = (0, 0);
    let to_bytes = |offset| {
        while units < offset
            && let Some(letter) = letters.next()
        {
            units += letter.len_utf16();
            bytes += letter.len_utf8();
        }
        bytes
    };
    offsets.into_iter().map(to_bytes).collect()
}

/// The designs of system font other than the default one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Design {
    Monospaced,
    Serif,
    Rounded,
}

/// A font family: files bundled with the app, or a design of the system font.
#[derive(Debug)]
pub struct FontFamily {
    files: &'static [&'static [u8]],
    design: Option<Design>,
}

impl FontFamily {
    /// The system's monospaced font, or the interface font where there is none.
    pub const MONOSPACED: Self = Self::designed(Design::Monospaced);
    /// The system's serif font, or the interface font where there is none.
    pub const SERIF: Self = Self::designed(Design::Serif);
    /// The system's rounded font, or the interface font where there is none.
    pub const ROUNDED: Self = Self::designed(Design::Rounded);

    /// Creates a family from font files, as `include_bytes!` returns them.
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
    fn eq(&self, other: &Self) -> bool {
        match (self.design, other.design) {
            (None, None) => std::ptr::eq(self.files, other.files),
            (one, other) => one == other,
        }
    }
}

/// The bytes of a font file, owned or memory-mapped.
pub type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// Maps a file into memory.
#[expect(unsafe_code, reason = "a file is mapped by the system alone")]
pub fn map(file: &Path) -> io::Result<Bytes> {
    let file = File::open(file)?;
    // SAFETY: what is mapped must not change while it is. Font files are never written in place:
    // the systems keep theirs where nobody can, and an update puts another file there.
    let bytes = unsafe { Mmap::map(&file) }?;
    Ok(Arc::new(bytes))
}

const INTERFACE_PATHS: [[&str; 2]; 6] = [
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

const DESKTOP_NAMES: [[&str; 2]; 7] = [
    ["AdwaitaSans-Regular.ttf", "AdwaitaSans-Italic.ttf"],
    ["Cantarell-VF.otf", "Cantarell-VF.otf"],
    ["Ubuntu[wdth,wght].ttf", "Ubuntu-Italic[wdth,wght].ttf"],
    ["NotoSans[wght].ttf", "NotoSans-Italic[wght].ttf"],
    ["NotoSans-Regular.ttf", "NotoSans-Italic.ttf"],
    ["DejaVuSans.ttf", "DejaVuSans-Oblique.ttf"],
    ["LiberationSans-Regular.ttf", "LiberationSans-Italic.ttf"],
];

// An app in the simulator sees the files of the Mac, and has those of the phone in a folder.
fn in_simulated_phone(file: &str) -> PathBuf {
    let root = std::env::var_os("SIMULATOR_ROOT").filter(|_| cfg!(target_abi = "sim"));
    match root {
        Some(root) => Path::new(&root).join(file.trim_start_matches('/')),
        None => PathBuf::from(file),
    }
}

/// Returns the upright and the italic interface font, or any installed font when neither is found.
pub fn interface() -> Option<[PathBuf; 2]> {
    let mut known = INTERFACE_PATHS
        .iter()
        .map(|files| files.map(in_simulated_phone));
    if let Some(files) = known.find(|[upright, _]| upright.exists()) {
        return Some(files);
    }
    if cfg!(any(target_vendor = "apple", target_os = "android")) {
        return None;
    }
    let installed = installed();
    let find = |name: &str| installed.iter().find(|file| file.ends_with(name)).cloned();
    let named = DESKTOP_NAMES.iter().find_map(|[upright, italic]| {
        let upright = find(upright)?;
        let italic = find(italic).unwrap_or_else(|| upright.clone());
        Some([upright, italic])
    });
    named.or_else(|| installed.first().map(|file| [file.clone(), file.clone()]))
}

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

/// Lists every installed font file, sorted by path.
pub fn installed() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for folder in FOLDERS {
        match folder.strip_prefix("~/") {
            Some(own) => {
                if let Some(home) = std::env::home_dir() {
                    collect_font_files(&home.join(own), &mut files);
                }
            }
            None => collect_font_files(Path::new(folder), &mut files),
        }
    }
    files
}

fn collect_font_files(folder: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort_unstable();
    for entry in entries {
        let kind = entry.extension().and_then(|kind| kind.to_str());
        match kind.map(str::to_ascii_lowercase).as_deref() {
            Some("ttf" | "ttc" | "otf" | "otc") => files.push(entry),
            _ if entry.is_dir() => collect_font_files(&entry, files),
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
        collect_font_files(&folder, &mut found);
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
