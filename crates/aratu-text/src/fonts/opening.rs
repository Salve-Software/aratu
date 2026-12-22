//! Opens the fonts of a platform and of an app, each in the cuts that are asked for.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_fonts::{Bytes, FaceId, FontFamily, FontSource};
use read_fonts::TableProvider;
use read_fonts::model::Font;
use read_fonts::model::attribute::Style;
use read_fonts::model::glyph::bitmap::BitmapSource;
use read_fonts::model::name::Encoded;
use read_fonts::types::{NameId, Tag};

use super::finding::{distance, fonts_of};
use super::shaping::{BOLD, LARGEST_ASKED, LIGHTER};
use super::tracking::{UNTOLD, spread_at, tracks, without_tracks};
use super::{Asked, BLANK, Colors, Cut, Fonts};

const WEIGHT: Tag = Tag::new(b"wght");

const OPTICAL_SIZE: Tag = Tag::new(b"opsz");

const ITALIC: Tag = Tag::new(b"ital");

/// A font of a file, and what all of its cuts have alike.
pub(super) struct Face {
    file: PathBuf,
    index: u32,
    font: Font,
    colors: Colors,
    is_apple_emoji: bool,
    leans: bool,
    sizes: Option<[f32; 2]>,
    pub(super) tracks: Vec<[f32; 2]>,
}

impl Face {
    fn new(file: PathBuf, index: u32, font: Font) -> Self {
        let pictures = font.bitmap_strikes().source();
        let in_color = matches!(pictures, Some(BitmapSource::Sbix | BitmapSource::Cbdt));
        let colors = match font.color_glyphs().is_empty() {
            false => Colors::Layers,
            true if in_color || font.tables().svg().is_ok() => Colors::Pictures,
            true => Colors::None,
        };
        let is_italic = font.default_attributes().style != Style::Normal;
        let leans = is_italic || font.axes().get_by_tag(ITALIC).is_some();
        let sizes = font.axes().get_by_tag(OPTICAL_SIZE);
        Self {
            file,
            index,
            colors,
            is_apple_emoji: pictures == Some(BitmapSource::Sbix),
            leans,
            sizes: sizes.map(|axis| [axis.min_value(), axis.max_value()]),
            tracks: tracks(&font).unwrap_or_default(),
            font,
        }
    }
}

/// The weight a font has that is the nearest to one.
pub(super) fn weight_near(font: &Font, wanted: f32) -> f32 {
    match font.axes().get_by_tag(WEIGHT) {
        Some(axis) => wanted.clamp(axis.min_value(), axis.max_value()),
        None => font.default_attributes().weight.value(),
    }
}

impl Fonts {
    /// Where the faces of a family are, which are opened the first time.
    fn family(&mut self, family: &'static FontFamily) -> Range<usize> {
        if let Some((_, faces)) = self.families.iter().find(|(known, _)| *known == family) {
            return faces.clone();
        }
        let first = self.faces.len();
        for file in family.files() {
            let bytes: Bytes = Arc::new(*file);
            let name = PathBuf::from(format!(
                "family {}, font {}",
                self.families.len(),
                self.faces.len()
            ));
            let fonts = (0..).map_while(|index| Some((index, Font::new(bytes.clone(), index)?)));
            let faces = fonts.map(|(index, font)| Face::new(name.clone(), index, font));
            self.faces.extend(faces);
        }
        self.families.push((family, first..self.faces.len()));
        first..self.faces.len()
    }

    /// The cut of a family for what a text asks, from the face of it that is the nearest to that.
    pub(crate) fn of_family(&mut self, family: &'static FontFamily, asked: Asked) -> Option<u16> {
        if let Some(design) = family.design() {
            let size = (asked.size > 0).then(|| f32::from(asked.size));
            let source = self.platform.find_design?(design, asked.weight, asked.italic, size)?;
            return self.cut_for(&source, asked);
        }
        let faces = self.family(family);
        let nearest = faces.min_by_key(|face| distance(&self.faces[*face].font, asked))?;
        let source = FontSource::from(self.faces[nearest].file.clone());
        Some(self.cut_of(nearest, source, None, asked))
    }

    /// The size to ask the fonts of a text of one for: 0 when none has other shapes at others.
    pub(crate) fn optical_size(
        &mut self,
        family: Option<&'static FontFamily>,
        italic: bool,
        size: f32,
    ) -> u16 {
        let at = usize::from(italic);
        let face = self.interface_faces[at].or_else(|| {
            let source = FontSource::from(self.interface[at].clone());
            self.interface_faces[at] = self.open(&source).map(|(face, _)| face);
            self.interface_faces[at]
        });
        if family.is_some_and(|family| family.design().is_some()) {
            return size.round().clamp(1.0, LARGEST_ASKED) as u16;
        }
        let own = family.map_or(0..0, |family| self.family(family));
        let faces = own.chain(face.map(usize::from));
        let sizes = faces.filter_map(|face| self.faces[face].sizes);
        let sizes = sizes.reduce(|[a, b], [c, d]| [a.min(c), b.max(d)]);
        sizes.map_or(0, |[least, most]| size.clamp(least, most).round() as u16)
    }

    /// The cut of the interface font for what a text asks.
    pub(crate) fn interface(&mut self, asked: Asked) -> u16 {
        let source = FontSource::from(self.interface[usize::from(asked.italic)].clone());
        let mut source = self.relative(&source, asked).unwrap_or(source);
        if let Some(weigh) = self.platform.weight_axis {
            source.axes.push((*b"wght", weigh(asked.weight)));
        }
        let cut = self.cut_for(&source, asked);
        cut.unwrap_or_else(|| self.blank_cut(asked))
    }

    /// A cut of a font that has no letters.
    pub(super) fn blank_cut(&mut self, asked: Asked) -> u16 {
        let font = Font::new(BLANK, 0).expect("a font of no tables");
        self.faces.push(Face::new(PathBuf::new(), 0, font));
        self.cut_of(self.faces.len() - 1, PathBuf::new().into(), None, asked)
    }

    /// The cut of the font a source names for what a text asks, made the first time.
    pub(super) fn cut_for(&mut self, source: &FontSource, asked: Asked) -> Option<u16> {
        let (face, instance) = self.open(source)?;
        Some(self.cut_of(usize::from(face), source.clone(), instance, asked))
    }

    fn cut_of(
        &mut self,
        at: usize,
        source: FontSource,
        instance: Option<u32>,
        asked: Asked,
    ) -> u16 {
        let face = &self.faces[at];
        let is_named = matches!(source.face, FaceId::Name(_));
        let mut axes = Vec::new();
        if !is_named {
            axes.push((*b"wght", f32::from(asked.weight)));
            axes.push((*b"ital", f32::from(u8::from(asked.italic))));
        }
        if let Some([least, most]) = face.sizes.filter(|_| asked.size > 0 && !is_named) {
            axes.push((*b"opsz", f32::from(asked.size).clamp(least, most)));
        }
        axes.extend_from_slice(&source.axes);
        axes.retain(|(tag, _)| face.font.axes().get_by_tag(Tag::new(tag)).is_some());
        let told = axes.iter().map(|(tag, value)| (Tag::new(tag), *value));
        let builder = face.font.instance_builder();
        let font = match instance {
            Some(instance) => builder.named_instance_with_overrides(instance, told),
            None => builder.variations(told),
        };
        let font = font.build();
        let is_drawn = face.colors == Colors::None;
        let leans = asked.italic && !face.leans && is_drawn;
        let thickened = is_drawn && !is_named && has_no_bold(&face.font, asked.weight);
        let is_same = |cut: &Cut| {
            let made = (usize::from(cut.face), cut.leans, cut.thickened);
            made == (at, leans, thickened)
                && cut.font.normalized_coords() == font.normalized_coords()
        };
        let known = self.cuts.iter().position(is_same);
        let cut = known.unwrap_or_else(|| {
            let em = f64::from(font.units_per_em().max(1));
            let line = font.metrics().h_line();
            let edges = line.map_or([0.0; 2], |line| {
                [line.ascender, line.descender].map(|edge| (edge.to_f64() / em) as f32)
            });
            self.cuts.push(Cut {
                source: FontSource { axes, ..source },
                colors: face.colors,
                is_apple_emoji: face.is_apple_emoji,
                leans,
                thickened,
                ascent: edges[0],
                descent: -edges[1],
                face: at as u16,
                plans: Vec::new(),
                font,
            });
            self.cuts.len() - 1
        });
        u16::try_from(cut).expect("fewer than 65,536 cuts of fonts")
    }

    /// The font a source names, opened if it is not yet, and the instance when it names one.
    fn open(&mut self, source: &FontSource) -> Option<(u16, Option<u32>)> {
        let opened = |faces: &[Face], index: u32| {
            let is_it = |face: &Face| face.index == index && face.file == source.file;
            faces.iter().position(is_it)
        };
        let known = match source.face {
            FaceId::Index(index) => opened(&self.faces, index),
            FaceId::Name(_) => None,
        };
        let (face, instance) = match known {
            Some(face) => (face, None),
            None => {
                let bytes = aratu_fonts::map(&source.file).ok()?;
                let (index, font, instance) = named(&bytes, &source.face)?;
                let face = opened(&self.faces, index).unwrap_or_else(|| {
                    let mut face = Face::new(source.file.clone(), index, font);
                    if spread_at(&face.tracks, UNTOLD) != 0.0 {
                        face.font = without_tracks(&bytes, index).unwrap_or(face.font);
                    }
                    self.faces.push(face);
                    self.faces.len() - 1
                });
                (face, instance)
            }
        };
        u16::try_from(face).ok().map(|face| (face, instance))
    }

    /// The font of the same family that is nearest to what is asked, where each weight has a file.
    fn relative(&mut self, source: &FontSource, asked: Asked) -> Option<FontSource> {
        self.platform.installed_fonts?;
        let (face, _) = self.open(source)?;
        let face = &self.faces[usize::from(face)];
        if face.font.axes().get_by_tag(WEIGHT).is_some() {
            return None;
        }
        let alike = |file: &PathBuf| start_of(file) == start_of(&source.file);
        let folder = source.file.parent()?.read_dir().ok()?;
        let files = folder.flatten().map(|entry| entry.path()).filter(alike);
        let family = |font: &Font| {
            let names = [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME];
            let mut names = names.into_iter().filter_map(|id| font.names().get(id));
            let name = names.find_map(|name| name.english_or_first());
            name.map(|name| name.name().chars().collect::<String>())
        };
        let own = family(&face.font);
        let relatives = files.flat_map(|file| fonts_of(&file));
        let relatives = relatives.filter(|(_, font)| family(font) == own);
        let nearest = relatives.min_by_key(|(_, font)| distance(font, asked));
        nearest.map(|(source, _)| source)
    }
}

/// What the names of the files of a family have alike.
fn start_of(file: &Path) -> Option<&[u8]> {
    file.file_name()?.as_encoded_bytes().get(..3)
}

/// FaceId font of a file is told, and which of its instances when it is told by the name of one.
fn named(bytes: &Bytes, which: &FaceId) -> Option<(u32, Font, Option<u32>)> {
    let name = match which {
        FaceId::Index(index) => return Some((*index, Font::new(bytes.clone(), *index)?, None)),
        FaceId::Name(name) => name,
    };
    let is_it = |font: &Font, id: NameId| {
        let known = font
            .names()
            .get(id)
            .and_then(|name| name.english_or_first());
        known.is_some_and(|known| is_same(known.name(), name))
    };
    let fonts = (0..).map_while(|index| Font::new(bytes.clone(), index).map(|font| (index, font)));
    for (index, font) in fonts {
        if is_it(&font, NameId::POSTSCRIPT_NAME) {
            return Some((index, font, None));
        }
        let instances = 0..font.named_instances().len();
        let instance = instances.into_iter().find(|at| {
            let instance = font.named_instances().get(*at);
            let id = instance.and_then(|instance| instance.postscript_name());
            id.is_some_and(|id| is_it(&font, id))
        });
        if instance.is_some() {
            return Some((index, font, instance));
        }
    }
    Some((0, Font::new(bytes.clone(), 0)?, None))
}

fn is_same(name: Encoded<'_>, other: &str) -> bool {
    name.chars().eq(other.chars())
}

/// Whether a bold weight is asked of a font that has none.
fn has_no_bold(font: &Font, weight: u16) -> bool {
    let wanted = f32::from(weight);
    let nearest = weight_near(font, wanted);
    wanted >= BOLD && nearest < BOLD && wanted - nearest >= LIGHTER
}
