//! The system that an app runs on, or was used on as its session is played: some of them scroll, select and
//! go back in other ways, and each has letters of its own.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use aratu_text::{FaceId, FontSource, Platform, TextSystem};

use crate::host::labels;
use crate::of_tests::OfTests;
use crate::tape::{fact, is_ever_on};

const LETTER_GAMMA_OF_ANDROID: f32 = 1.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum System {
    Iphone,
    Android,
    Desktop,
}

const OWN: System = if cfg!(target_os = "ios") {
    System::Iphone
} else if cfg!(target_os = "android") {
    System::Android
} else {
    System::Desktop
};

static IS_EVER_ANOTHER: OfTests = OfTests::new();

thread_local! {
    static ANOTHER: Cell<Option<System>> = const { Cell::new(None) };
    static LETTERS: RefCell<Option<[PathBuf; 2]>> = const { RefCell::new(None) };
}

pub(crate) fn system() -> System {
    if OWN != System::Desktop || !IS_EVER_ANOTHER.is_on() {
        return OWN;
    }
    ANOTHER.get().unwrap_or(OWN)
}

pub(crate) fn do_as_on(name: Option<&str>, letters: Option<[PathBuf; 2]>) {
    IS_EVER_ANOTHER.turn_on();
    ANOTHER.set(match name {
        Some("ios") => Some(System::Iphone),
        Some("android") => Some(System::Android),
        _ => None,
    });
    LETTERS.set(letters);
    labels::forget_text_system();
}

pub(crate) type DoesAs = (Option<System>, Option<[PathBuf; 2]>);

pub(crate) fn of_app() -> DoesAs {
    if !IS_EVER_ANOTHER.is_on() {
        return (None, None);
    }
    (ANOTHER.get(), LETTERS.with_borrow(Clone::clone))
}

pub(crate) fn set_for_work((system, letters): DoesAs) {
    if !IS_EVER_ANOTHER.is_on() {
        return;
    }
    let is_another = ANOTHER.replace(system) != system;
    if LETTERS.replace(letters.clone()) != letters || is_another {
        labels::forget_text_system();
    }
}

type ToldFont = (PathBuf, Result<u32, String>, Vec<([u8; 4], f32)>);

fn told(font: FontSource) -> ToldFont {
    let FontSource { file, face, axes } = font;
    let face = match face {
        FaceId::Index(index) => Ok(index),
        FaceId::Name(name) => Err(name),
    };
    (file, face, axes)
}

fn font_of((file, face, axes): ToldFont) -> FontSource {
    let face = face.map_or_else(FaceId::Name, FaceId::Index);
    FontSource { file, face, axes }
}

// Those of a phone are only here if it is a simulated one, or if `aratu run` brought them.
fn taped_fallback(text: &str, weight: u16, italic: bool, size: Option<f32>) -> Vec<FontSource> {
    let find = || {
        let find = aratu_shell::text_platform().find_fallback;
        find.map_or_else(Vec::new, |find| find(text, weight, italic, size))
    };
    let question = || format!("fonts for {text:?}, {weight}, {italic}, {size:?}");
    let fonts: Vec<ToldFont> = fact(question, || find().into_iter().map(told).collect());
    let here = fonts.into_iter().map(|(file, face, axes)| {
        let file = file_here(file)?;
        Some(font_of((file, face, axes)))
    });
    here.collect::<Option<_>>().unwrap_or_else(find)
}

fn file_here(file: PathBuf) -> Option<PathBuf> {
    if file.is_file() {
        return Some(file);
    }
    let brought = LETTERS.with_borrow(|letters| {
        let [upright, _] = letters.as_ref()?;
        Some(upright.with_file_name(file.file_name()?))
    });
    brought.filter(|file| file.is_file())
}

fn taped_emoji_metrics(size: f32) -> [f32; 2] {
    let measure = || {
        let measure = aratu_shell::text_platform().emoji_metrics;
        measure.map_or([size, 0.0], |measure| measure(size))
    };
    fact(|| format!("size of an emoji at {size}"), measure)
}

pub(crate) fn text_system() -> TextSystem {
    let text = TextSystem::new();
    let mut platform = aratu_shell::text_platform();
    if is_ever_on() {
        platform.find_fallback = platform.find_fallback.and(Some(taped_fallback));
        platform.emoji_metrics = platform.emoji_metrics.and(Some(taped_emoji_metrics));
    }
    if !IS_EVER_ANOTHER.is_on() {
        return text.with_platform(platform);
    }
    let text = match system() {
        System::Android => text.with_icons_of_android(),
        System::Iphone | System::Desktop => text,
    };
    let Some(letters) = LETTERS.with_borrow(Clone::clone) else {
        return text.with_platform(platform);
    };
    if system() == System::Android {
        platform = Platform {
            weights: None,
            outline: None,
            paint: None,
            emoji_metrics: None,
            has_whole_pixel_rows: true,
            letter_gamma: Some(LETTER_GAMMA_OF_ANDROID),
            ..platform
        };
    }
    text.with_platform(platform).with_interface(letters)
}
