//! How a text looks, and what that asks of fonts.

use aratu_fonts::FontFamily;
use aratu_scene::Rgba;
use harfrust::{Feature, Tag};

use crate::fonts::Asked;

/// Stroke thickness from 100 to 900, as CSS and OpenType number it.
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

/// Where each line sits across the width of its paragraph, in the direction of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// How a text looks. With no `family` it is set in the one of the text system, if it has any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub family: Option<&'static FontFamily>,
    pub size: f32,
    pub line_height: f32,
    pub color: Rgba,
    pub weight: Weight,
    pub italic: bool,
    pub align: Align,
    pub max_lines: Option<u32>,
    pub letter_spacing: f32,
    pub tabular: bool,
}

impl TextStyle {
    pub fn new(size: f32, color: Rgba) -> Self {
        Self {
            family: None,
            size,
            line_height: (size * 1.25).round(),
            color,
            weight: Weight::REGULAR,
            italic: false,
            align: Align::Start,
            max_lines: None,
            letter_spacing: 0.0,
            tabular: false,
        }
    }

    /// What it puts after each letter, in ems.
    pub(crate) fn spread(&self) -> f32 {
        self.letter_spacing / self.size.max(f32::MIN_POSITIVE)
    }
}

/// What a style asks of fonts, and the ones it is set in: that of its family first, if it has one,
/// and then the interface font.
pub(crate) struct FontStyle {
    pub(crate) family: Option<&'static FontFamily>,
    pub(crate) asked: Asked,
    pub(crate) apart: bool,
    pub(crate) tabular: bool,
    pub(crate) cuts: Vec<u16>,
    pub(crate) features: Vec<Feature>,
}

/// What every font is told: this crate spreads the glyphs itself.
const UNTRACKED: (&[u8; 4], u32) = (b"trak", 0);

/// What a font is told for letters kept apart, which make no ligatures, and for digits of one width.
const APART: [(&[u8; 4], u32); 2] = [(b"liga", 0), (b"clig", 0)];

const TABULAR: (&[u8; 4], u32) = (b"tnum", 1);

impl FontStyle {
    pub(crate) fn new(style: TextStyle, asked: Asked, cuts: Vec<u16>) -> Self {
        let (apart, tabular) = (style.letter_spacing != 0.0, style.tabular);
        let apart_from = APART.into_iter().filter(|_| apart);
        let told = std::iter::once(UNTRACKED).chain(apart_from);
        let told = told.chain(tabular.then_some(TABULAR));
        Self {
            family: style.family,
            asked,
            apart,
            tabular,
            cuts,
            features: told
                .map(|(tag, value)| Feature::new(Tag::new(tag), value, ..))
                .collect(),
        }
    }
}
