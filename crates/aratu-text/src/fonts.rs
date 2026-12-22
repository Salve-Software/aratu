//! The fonts in use: each opened once, the cuts of them that styles take, and which has a letter.

pub(crate) mod finding;
mod opening;
pub(crate) mod outline;
pub(crate) mod shaping;
mod tracking;

use std::ops::Range;
use std::path::PathBuf;

use aratu_fonts::{FontFamily, FontSource, Platform};
use harfrust::{Buffer, ShapePlan};
use read_fonts::model::Font;
use rustc_hash::FxHashSet;

use crate::icons::{Icon, Icons};
use finding::Found;
use opening::Face;

/// A font of no tables, for a system that has none: every letter is missing from it.
const BLANK: &[u8] = &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// How a font keeps its color glyphs, if it has any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Colors {
    None,
    Layers,
    Pictures,
}

/// What a text asks of any font it is set in; no `size` when the shapes do not change with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Asked {
    pub weight: u16,
    pub italic: bool,
    pub size: u16,
}

/// A font at a weight and an optical size, as far as it has those: what shapes and draws glyphs.
pub(crate) struct Cut {
    pub font: Font,
    pub source: FontSource,
    pub colors: Colors,
    pub leans: bool,
    thickened: bool,
    pub is_apple_emoji: bool,
    pub ascent: f32,
    pub descent: f32,
    face: u16,
    plans: Vec<ShapePlan>,
}

pub(crate) struct Fonts {
    pub platform: Platform,
    interface: [PathBuf; 2],
    interface_faces: [Option<u16>; 2],
    faces: Vec<Face>,
    cuts: Vec<Cut>,
    found: Vec<Found>,
    families: Vec<(&'static FontFamily, Range<usize>)>,
    icons: Icons,
    icon_cut: Option<u16>,
    given_up: FxHashSet<Box<str>>,
    buffer: Buffer,
}

impl Fonts {
    /// Knows where the interface font is; opens each only once a text needs it.
    pub(crate) fn new() -> Self {
        Self {
            platform: Platform::default(),
            interface: aratu_fonts::interface().unwrap_or_default(),
            interface_faces: [None; 2],
            faces: Vec::new(),
            cuts: Vec::new(),
            found: Vec::new(),
            families: Vec::new(),
            icons: Icons::default(),
            icon_cut: None,
            given_up: FxHashSet::default(),
            buffer: Buffer::new(),
        }
    }

    pub(crate) fn cut(&self, cut: u16) -> &Cut {
        &self.cuts[usize::from(cut)]
    }

    /// Whether a cut has the icons.
    pub(crate) fn is_of_icons(&self, cut: u16) -> bool {
        self.icon_cut == Some(cut)
    }

    /// The cut that has the icons, which stand on the baseline an em tall, and the glyph of one.
    pub(crate) fn icon(&mut self, icon: Icon) -> (u16, u16) {
        let cut = self.icon_cut.unwrap_or_else(|| {
            let cut = self.blank_cut(Asked::default());
            self.cuts[usize::from(cut)].ascent = 1.0;
            cut
        });
        self.icon_cut = Some(cut);
        (cut, self.icons.number(icon))
    }
}
