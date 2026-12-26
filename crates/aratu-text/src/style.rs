use aratu_fonts::FontFamily;
use aratu_scene::Rgba;
use harfrust::{Feature, Tag};

use crate::fonts::FontRequest;
use crate::row_box::Reach;

/// A font weight from 100 to 900.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Weight(pub u16);

impl Weight {
    pub const THIN: Self = Self(100);
    pub const LIGHT: Self = Self(300);
    pub const REGULAR: Self = Self(400);
    pub const MEDIUM: Self = Self(500);
    pub const SEMIBOLD: Self = Self(600);
    pub const BOLD: Self = Self(700);
    pub const HEAVY: Self = Self(800);
    pub const BLACK: Self = Self(900);
}

/// Where a text stands in the room it has: across in the direction of the text, and down from the top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

impl Align {
    pub(crate) fn part_before(self) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Center => 0.5,
            Self::End => 1.0,
        }
    }
}

/// Which words go in each line of a text that is wider than its room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineBreaks {
    /// All that fit, one line after the other.
    #[default]
    Greedy,
    /// Those that leave the least room in the lines of a paragraph, as a `TextView` breaks them.
    Optimal,
}

/// The style of a text. `family` and `line_height` are otherwise the default font and its own height.
/// `line_align` places letters in a taller row, and `vertical_align` rows in a taller box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub family: Option<&'static FontFamily>,
    pub size: f32,
    pub line_height: Option<f32>,
    pub color: Rgba,
    pub weight: Weight,
    pub italic: bool,
    pub align: Align,
    pub line_align: Align,
    pub vertical_align: Align,
    /// Keeps rows whole pixels above the last one, as `UILabel` does, not each at its nearest pixel.
    pub snaps_to_last_line: bool,
    /// Has letters start at whole pixels and be as wide as some, as a `TextView` does.
    pub snaps_letters: bool,
    pub line_breaks: LineBreaks,
    /// Has the spaces of each row that wraps take what is left of its room.
    pub justifies: bool,
    pub max_lines: Option<u32>,
    /// Ends a text that goes on after `max_lines` with an ellipsis, not after its last whole word.
    pub has_ellipsis: bool,
    pub letter_spacing: f32,
    pub tabular: bool,
}

impl TextStyle {
    pub fn new(size: f32, color: Rgba) -> Self {
        Self {
            family: None,
            size,
            line_height: None,
            color,
            weight: Weight::REGULAR,
            italic: false,
            align: Align::Start,
            line_align: Align::Center,
            vertical_align: Align::Start,
            snaps_to_last_line: false,
            snaps_letters: false,
            line_breaks: LineBreaks::Greedy,
            justifies: false,
            max_lines: None,
            has_ellipsis: true,
            letter_spacing: 0.0,
            tabular: false,
        }
    }

    pub(crate) fn letter_spacing_ems(&self) -> f32 {
        self.letter_spacing / self.size.max(f32::MIN_POSITIVE)
    }
}

pub(crate) struct FontStyle {
    pub(crate) family: Option<&'static FontFamily>,
    pub(crate) request: FontRequest,
    pub(crate) is_spaced: bool,
    pub(crate) is_tabular: bool,
    pub(crate) snaps_letters: bool,
    pub(crate) fonts: Vec<u16>,
    pub(crate) reach: Reach,
    pub(crate) features: Vec<Feature>,
}

// Tracking is applied by this crate.
const NO_TRACKING: (&[u8; 4], u32) = (b"trak", 0);
const NO_LIGATURES: [(&[u8; 4], u32); 2] = [(b"liga", 0), (b"clig", 0)];
const TABULAR_FIGURES: (&[u8; 4], u32) = (b"tnum", 1);

impl FontStyle {
    pub(crate) fn new(
        style: TextStyle,
        request: FontRequest,
        fonts: Vec<u16>,
        reach: Reach,
    ) -> Self {
        let (is_spaced, is_tabular) = (style.letter_spacing != 0.0, style.tabular);
        let no_ligatures = NO_LIGATURES.into_iter().filter(|_| is_spaced);
        let features = std::iter::once(NO_TRACKING).chain(no_ligatures);
        let features = features.chain(is_tabular.then_some(TABULAR_FIGURES));
        Self {
            family: style.family,
            request,
            is_spaced,
            is_tabular,
            snaps_letters: style.snaps_letters,
            fonts,
            reach,
            features: features
                .map(|(tag, value)| Feature::new(Tag::new(tag), value, ..))
                .collect(),
        }
    }
}
