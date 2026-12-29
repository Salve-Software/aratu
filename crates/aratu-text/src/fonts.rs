//! The open fonts and their instances.

mod advances;
pub(crate) mod fallback;
mod instances;
mod layout;
pub(crate) mod outline;
mod plain;
mod rules;
pub(crate) mod shaping;
mod tracking;

use std::ops::Range;
use std::path::PathBuf;

use aratu_fonts::{FontFamily, FontSource, Platform};
use harfrust::{Buffer, ShapePlan};
use read_fonts::model::Font;
use rustc_hash::FxHashSet;

use crate::icons::{Icon, Icons};
use crate::row_box::Reach;
use crate::style::Weight;
use advances::Advances;
use fallback::FallbackFont;
use instances::{Face, NamedFace};
use plain::PlainWords;

const LIGHTEST: u16 = 1;
const HEAVIEST: u16 = 1_000;
const EMPTY_FONT: &[u8] = &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColorFormat {
    None,
    Layers,
    Bitmaps,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FontRequest {
    pub weight: u16,
    pub italic: bool,
    pub size: u16,
}

pub(crate) struct FontInstance {
    pub font: Font,
    pub source: FontSource,
    pub colors: ColorFormat,
    pub fake_italic: bool,
    fake_bold: bool,
    pub is_apple_emoji: bool,
    has_whole_sizes: bool,
    pub reach: Reach,
    face: u16,
    plans: Vec<Plan>,
    advances: Option<Advances>,
}

struct Plan {
    shaping: ShapePlan,
    plain_words: PlainWords,
}

pub(crate) struct Fonts {
    pub platform: Platform,
    pub added_weight: i16,
    interface: [PathBuf; 2],
    interface_faces: [Option<u16>; 2],
    faces: Vec<Face>,
    named_faces: Vec<NamedFace>,
    instances: Vec<FontInstance>,
    fallbacks: Vec<FallbackFont>,
    families: Vec<(&'static FontFamily, Range<usize>)>,
    pub icons: Icons,
    pub icons_are_those_of_android: bool,
    icon_font: Option<u16>,
    missing_letters: FxHashSet<Box<str>>,
    buffer: Buffer,
}

impl Fonts {
    pub(crate) fn new() -> Self {
        Self {
            platform: Platform::default(),
            added_weight: 0,
            interface: aratu_fonts::interface().unwrap_or_default(),
            interface_faces: [None; 2],
            faces: Vec::new(),
            named_faces: Vec::new(),
            instances: Vec::new(),
            fallbacks: Vec::new(),
            families: Vec::new(),
            icons: Icons::default(),
            icons_are_those_of_android: false,
            icon_font: None,
            missing_letters: FxHashSet::default(),
            buffer: Buffer::new(),
        }
    }

    pub(crate) fn set_interface(&mut self, files: [PathBuf; 2]) {
        self.interface = files;
        self.interface_faces = [None; 2];
    }

    pub(crate) fn instance(&self, cut: u16) -> &FontInstance {
        &self.instances[usize::from(cut)]
    }

    pub(crate) fn is_icon_font(&self, cut: u16) -> bool {
        self.icon_font == Some(cut)
    }

    pub(crate) fn icon_glyph(
        &mut self,
        icon: Icon,
        weight: Weight,
        is_mirrored: bool,
    ) -> (u16, u16) {
        let cut = self.icon_font.unwrap_or_else(|| {
            let cut = self.empty_font(FontRequest::default());
            self.instances[usize::from(cut)].reach = Reach::EM_BOX;
            cut
        });
        self.icon_font = Some(cut);
        let icon = if self.icons_are_those_of_android {
            icon.as_on_android()
        } else {
            icon
        };
        let (shown, added) = (self.weight_of(weight), self.added_weight);
        (cut, self.icons.index_of(icon, (shown, added), is_mirrored))
    }

    pub(crate) fn weight_of(&self, written: Weight) -> Weight {
        let (Weight(weight), added) = (written, self.added_weight);
        if added == 0 {
            return written;
        }
        let heavier = match self.platform.weights {
            Some(weights) => (weights.heavier)(weight, added),
            None => weight.saturating_add_signed(added),
        };
        Weight(heavier.clamp(LIGHTEST, HEAVIEST))
    }
}
