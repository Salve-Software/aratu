//! Opens fonts and creates their instances.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_fonts::{Bytes, FaceId, FontFamily, FontSource};
use harfrust::Feature;
use read_fonts::TableProvider;
use read_fonts::model::Font;
use read_fonts::model::attribute::Style;
use read_fonts::model::glyph::bitmap::BitmapSource;
use read_fonts::model::name::Encoded;
use read_fonts::tables::head::{Flags, Head};
use read_fonts::types::{NameId, Tag};

use super::advances::Advances;
use super::fallback::{fonts_of, style_distance};
use super::rules::FreeLetters;
use super::shaping::{MAX_OPTICAL_SIZE, MIN_BOLD, MIN_WEIGHT_GAP};
use super::tracking::{ASSUMED_SIZE, read_tracking, tracking_at, without_trak};
use super::{ColorFormat, EMPTY_FONT, FontInstance, FontRequest, Fonts};
use crate::row_box::Reach;

const WEIGHT: Tag = Tag::new(b"wght");
const OPTICAL_SIZE: Tag = Tag::new(b"opsz");
const ITALIC: Tag = Tag::new(b"ital");

pub(super) struct Face {
    file: PathBuf,
    index: u32,
    font: Font,
    colors: ColorFormat,
    is_apple_emoji: bool,
    has_whole_sizes: bool,
    has_italic: bool,
    optical_sizes: Option<[f32; 2]>,
    pub(super) tracking: Vec<[f32; 2]>,
    free_letters: Vec<FreeLetters>,
}

pub(super) struct NamedFace {
    file: PathBuf,
    name: String,
    face: usize,
    instance: Option<u32>,
}

impl Face {
    fn new(file: PathBuf, index: u32, font: Font) -> Self {
        let pictures = font.bitmap_strikes().source();
        let in_color = matches!(pictures, Some(BitmapSource::Sbix | BitmapSource::Cbdt));
        let colors = match font.color_glyphs().is_empty() {
            false => ColorFormat::Layers,
            true if in_color || font.tables().svg().is_ok() => ColorFormat::Bitmaps,
            true => ColorFormat::None,
        };
        let is_italic = font.default_attributes().style != Style::Normal;
        let fake_italic = is_italic || font.axes().get_by_tag(ITALIC).is_some();
        let sizes = font.axes().get_by_tag(OPTICAL_SIZE);
        let tables = font.tables();
        let asks_for_whole = |head: Head| head.flags().contains(Flags::FORCE_INTEGER_PPEM);
        Self {
            file,
            index,
            colors,
            is_apple_emoji: pictures == Some(BitmapSource::Sbix),
            has_whole_sizes: tables.glyf().is_ok() && tables.head().is_ok_and(asks_for_whole),
            has_italic: fake_italic,
            optical_sizes: sizes.map(|axis| [axis.min_value(), axis.max_value()]),
            tracking: read_tracking(&font).unwrap_or_default(),
            free_letters: Vec::new(),
            font,
        }
    }

    pub(super) fn free_letters(&mut self, features: &[Feature]) -> &mut FreeLetters {
        let mut known = self.free_letters.iter();
        let at = known.position(|letters| letters.has_features(features));
        let at = at.unwrap_or_else(|| {
            let letters = FreeLetters::new(self.font.clone(), features);
            self.free_letters.push(letters);
            self.free_letters.len() - 1
        });
        &mut self.free_letters[at]
    }
}

pub(super) fn nearest_weight(font: &Font, wanted: f32) -> f32 {
    match font.axes().get_by_tag(WEIGHT) {
        Some(axis) => wanted.clamp(axis.min_value(), axis.max_value()),
        None => font.default_attributes().weight.value(),
    }
}

impl Fonts {
    fn open_family(&mut self, family: &'static FontFamily) -> Range<usize> {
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

    pub(crate) fn family_font(
        &mut self,
        family: &'static FontFamily,
        request: FontRequest,
    ) -> Option<u16> {
        if let Some(design) = family.design() {
            let size = (request.size > 0).then(|| f32::from(request.size));
            let source = self.platform.find_design?(design, request.weight, request.italic, size)?;
            return self.font_from(&source, request);
        }
        let faces = self.open_family(family);
        let nearest = faces.min_by_key(|face| style_distance(&self.faces[*face].font, request))?;
        let source = FontSource::from(self.faces[nearest].file.clone());
        Some(self.instance_of(nearest, source, None, request))
    }

    pub(crate) fn optical_size(
        &mut self,
        family: Option<&'static FontFamily>,
        italic: bool,
        size: f32,
    ) -> u16 {
        let at = usize::from(italic);
        let face = self.interface_faces[at].or_else(|| {
            let source = FontSource::from(self.interface[at].clone());
            self.interface_faces[at] = self.open_face(&source).map(|(face, _)| face);
            self.interface_faces[at]
        });
        if family.is_some_and(|family| family.design().is_some()) {
            return size.round().clamp(1.0, MAX_OPTICAL_SIZE) as u16;
        }
        let family_faces = family.map_or(0..0, |family| self.open_family(family));
        let faces = family_faces.chain(face.map(usize::from));
        let sizes = faces.filter_map(|face| self.faces[face].optical_sizes);
        let sizes = sizes.reduce(|[a, b], [c, d]| [a.min(c), b.max(d)]);
        sizes.map_or(0, |[least, most]| size.clamp(least, most).round() as u16)
    }

    pub(crate) fn interface_font(&mut self, request: FontRequest) -> u16 {
        let source = FontSource::from(self.interface[usize::from(request.italic)].clone());
        let mut source = self.nearest_in_family(&source, request).unwrap_or(source);
        if let Some(weights) = self.platform.weights {
            source.axes.push((*b"wght", (weights.axis)(request.weight)));
        }
        let cut = self.font_from(&source, request);
        cut.unwrap_or_else(|| self.empty_font(request))
    }

    pub(super) fn empty_font(&mut self, request: FontRequest) -> u16 {
        let font = Font::new(EMPTY_FONT, 0).expect("a font of no tables");
        self.faces.push(Face::new(PathBuf::new(), 0, font));
        self.instance_of(self.faces.len() - 1, PathBuf::new().into(), None, request)
    }

    pub(super) fn font_from(&mut self, source: &FontSource, request: FontRequest) -> Option<u16> {
        let (face, instance) = self.open_face(source)?;
        Some(self.instance_of(usize::from(face), source.clone(), instance, request))
    }

    fn instance_of(
        &mut self,
        at: usize,
        source: FontSource,
        instance: Option<u32>,
        request: FontRequest,
    ) -> u16 {
        let face = &self.faces[at];
        let is_named = matches!(source.face, FaceId::Name(_));
        let mut axes = Vec::new();
        if !is_named {
            axes.push((*b"wght", f32::from(request.weight)));
            axes.push((*b"ital", f32::from(u8::from(request.italic))));
        }
        if let Some([least, most]) = face.optical_sizes.filter(|_| request.size > 0 && !is_named) {
            axes.push((*b"opsz", f32::from(request.size).clamp(least, most)));
        }
        axes.extend_from_slice(&source.axes);
        axes.retain(|(tag, _)| face.font.axes().get_by_tag(Tag::new(tag)).is_some());
        let values = axes.iter().map(|(tag, value)| (Tag::new(tag), *value));
        let builder = face.font.instance_builder();
        let font = match instance {
            Some(instance) => builder.named_instance_with_overrides(instance, values),
            None => builder.variations(values),
        };
        let font = font.build();
        let is_drawn = face.colors == ColorFormat::None;
        let fake_italic = request.italic && !face.has_italic && is_drawn;
        let fake_bold = is_drawn && !is_named && needs_fake_bold(&face.font, request.weight);
        let is_same = |cut: &FontInstance| {
            let made = (usize::from(cut.face), cut.fake_italic, cut.fake_bold);
            made == (at, fake_italic, fake_bold)
                && cut.font.normalized_coords() == font.normalized_coords()
        };
        let known = self.instances.iter().position(is_same);
        let cut = known.unwrap_or_else(|| {
            let em = f64::from(font.units_per_em().max(1));
            let line = font.metrics().h_line();
            let [ascent, descent] = line.map_or([0.0; 2], |line| {
                [line.ascender, -line.descender].map(|edge| (edge.to_f64() / em) as f32)
            });
            let is_varied = !font.normalized_coords().is_empty();
            self.instances.push(FontInstance {
                source: FontSource { axes, ..source },
                colors: face.colors,
                is_apple_emoji: face.is_apple_emoji,
                has_whole_sizes: face.has_whole_sizes,
                fake_italic,
                fake_bold,
                reach: Reach { ascent, descent },
                face: at as u16,
                plans: Vec::new(),
                advances: is_varied.then(Advances::new),
                font,
            });
            self.instances.len() - 1
        });
        u16::try_from(cut).expect("fewer than 65,536 cuts of fonts")
    }

    fn open_face(&mut self, source: &FontSource) -> Option<(u16, Option<u32>)> {
        let known = match &source.face {
            FaceId::Index(index) => self.opened(&source.file, *index).map(|face| (face, None)),
            FaceId::Name(name) => {
                let is_it = |known: &&NamedFace| known.name == *name && known.file == source.file;
                let known = self.named_faces.iter().find(is_it);
                known.map(|known| (known.face, known.instance))
            }
        };
        let (face, instance) = known.or_else(|| self.read_face(source))?;
        u16::try_from(face).ok().map(|face| (face, instance))
    }

    fn opened(&self, file: &Path, index: u32) -> Option<usize> {
        let is_it = |face: &Face| face.index == index && face.file == file;
        self.faces.iter().position(is_it)
    }

    fn read_face(&mut self, source: &FontSource) -> Option<(usize, Option<u32>)> {
        let bytes = aratu_fonts::map(&source.file).ok()?;
        let (index, font, instance) = find_named_face(&bytes, &source.face)?;
        let face = self.opened(&source.file, index).unwrap_or_else(|| {
            let mut face = Face::new(source.file.clone(), index, font);
            if tracking_at(&face.tracking, ASSUMED_SIZE) != 0.0 {
                face.font = without_trak(&bytes, index).unwrap_or(face.font);
            }
            self.faces.push(face);
            self.faces.len() - 1
        });
        if let FaceId::Name(name) = &source.face {
            self.named_faces.push(NamedFace {
                file: source.file.clone(),
                name: name.clone(),
                face,
                instance,
            });
        }
        Some((face, instance))
    }

    fn nearest_in_family(
        &mut self,
        source: &FontSource,
        request: FontRequest,
    ) -> Option<FontSource> {
        self.platform.installed_fonts?;
        let (face, _) = self.open_face(source)?;
        let face = &self.faces[usize::from(face)];
        if face.font.axes().get_by_tag(WEIGHT).is_some() {
            return None;
        }
        let alike = |file: &PathBuf| file_prefix(file) == file_prefix(&source.file);
        let folder = source.file.parent()?.read_dir().ok()?;
        let files = folder.flatten().map(|entry| entry.path()).filter(alike);
        let family = |font: &Font| {
            let names = [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME];
            let mut names = names.into_iter().filter_map(|id| font.names().get(id));
            let name = names.find_map(|name| name.english_or_first());
            name.map(|name| name.name().chars().collect::<String>())
        };
        let family_faces = family(&face.font);
        let relatives = files.flat_map(|file| fonts_of(&file));
        let relatives = relatives.filter(|(_, font)| family(font) == family_faces);
        let nearest = relatives.min_by_key(|(_, font)| style_distance(font, request));
        nearest.map(|(source, _)| source)
    }
}

fn file_prefix(file: &Path) -> Option<&[u8]> {
    file.file_name()?.as_encoded_bytes().get(..3)
}

fn find_named_face(bytes: &Bytes, which: &FaceId) -> Option<(u32, Font, Option<u32>)> {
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

fn needs_fake_bold(font: &Font, weight: u16) -> bool {
    let wanted = f32::from(weight);
    let nearest = nearest_weight(font, wanted);
    wanted >= MIN_BOLD && nearest < MIN_BOLD && wanted - nearest >= MIN_WEIGHT_GAP
}
