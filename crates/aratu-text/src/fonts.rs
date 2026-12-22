//! The fonts in use: each opened once, the cuts of them that styles take, and which has a letter.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aratu_fonts::{Bytes, FontFamily, Platform, Source, Which};
use aratu_vector::{Affine, Rasterizer, Step, Stroke, TOLERANCE, stroke};
use harfrust::{
    Buffer, Direction, Feature, Script, ShapeOptions, ShapePlan, ShapePlanKey, ShaperFont,
};
use read_fonts::model::attribute::Style;
use read_fonts::model::glyph::bitmap::BitmapSource;
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions, PathSink};
use read_fonts::model::name::Encoded;
use read_fonts::model::{Blob, Font, TableFunction};
use read_fonts::types::{Fixed, GlyphId, NameId, Tag};
use read_fonts::{FontRef, TableProvider};
use rustc_hash::FxHashSet;

use crate::icons::{Icon, Icons};

const WEIGHT: Tag = Tag::new(b"wght");
const OPTICAL_SIZE: Tag = Tag::new(b"opsz");
const ITALIC: Tag = Tag::new(b"ital");
const TRACKS: Tag = Tag::new(b"trak");

/// A font of no tables, for a system that has none: every letter is missing from it.
const BLANK: &[u8] = &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

/// How much thicker the lines of a font with no bold are made for one, in ems, as on Android.
const THICKER: f32 = 1.0 / 34.0;
/// The lightest of the bold weights, and how much lighter than one asked for a font has to be.
const BOLD: f32 = 600.0;
const LIGHTER: f32 = 200.0;

/// What follows a letter to have it shown as an emoji.
const IN_COLOR: char = '\u{fe0f}';

/// The largest size a font of the system is asked for, past which its shapes stay.
const LARGEST_ASKED: f32 = 256.0;
/// The part of the space around one of Apple's emoji that is before it.
const BESIDE_EMOJI: f32 = 0.4;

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

/// A font of a file, and what all of its cuts have alike.
struct Face {
    file: PathBuf,
    index: u32,
    font: Font,
    colors: Colors,
    is_apple_emoji: bool,
    leans: bool,
    sizes: Option<[f32; 2]>,
    tracks: Vec<[f32; 2]>,
}

/// A font at a weight and an optical size, as far as it has those: what shapes and draws glyphs.
pub(crate) struct Cut {
    pub font: Font,
    pub source: Source,
    pub colors: Colors,
    pub leans: bool,
    thickened: bool,
    pub is_apple_emoji: bool,
    pub ascent: f32,
    pub descent: f32,
    face: u16,
    plans: Vec<ShapePlan>,
}

/// A font found for texts that the interface font does not have all of.
struct Found {
    asked: Asked,
    source: Source,
}

/// Part of a word: letters of one script, set in one cut.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub bytes: Range<usize>,
    pub cut: u16,
    pub script: Option<Script>,
}

/// A glyph as shaped, with advance and offsets in ems, and the byte its cluster starts at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shaped {
    pub id: u16,
    pub cut: u16,
    pub start: usize,
    pub advance: f32,
    pub offset: [f32; 2],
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

/// Hands a rasterizer the outline of a glyph as fonts tell it, and keeps it when it has where to.
pub(crate) struct Outline<'a> {
    pen: &'a mut Rasterizer,
    kept: Option<Vec<Step>>,
}

impl<'a> Outline<'a> {
    pub fn new(pen: &'a mut Rasterizer) -> Self {
        Self { pen, kept: None }
    }

    fn take(&mut self, step: Step) {
        self.pen.take(step);
        if let Some(kept) = &mut self.kept {
            kept.push(step);
        }
    }
}

impl PathSink for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.take(Step::Move([x, y]));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.take(Step::Line([x, y]));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.take(Step::Quad([[cx, cy], [x, y]]));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.take(Step::Cubic([[cx0, cy0], [cx1, cy1], [x, y]]));
    }

    fn close(&mut self) {
        self.take(Step::Close);
    }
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

impl Fonts {
    /// Knows where the interface font is; opens each only once a text needs it.
    pub fn new() -> Self {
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

    pub fn cut(&self, cut: u16) -> &Cut {
        &self.cuts[usize::from(cut)]
    }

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
    pub fn of_family(&mut self, family: &'static FontFamily, asked: Asked) -> Option<u16> {
        if let Some(design) = family.design() {
            let size = (asked.size > 0).then(|| f32::from(asked.size));
            let source = self.platform.designed?(design, asked.weight, asked.italic, size)?;
            return self.cut_for(&source, asked);
        }
        let faces = self.family(family);
        let nearest = faces.min_by_key(|face| distance(&self.faces[*face].font, asked))?;
        let source = Source::from(self.faces[nearest].file.clone());
        Some(self.cut_of(nearest, source, None, asked))
    }

    /// The size to ask the fonts of a text of one for: 0 when none has other shapes at others.
    pub fn optical_size(
        &mut self,
        family: Option<&'static FontFamily>,
        italic: bool,
        size: f32,
    ) -> u16 {
        let at = usize::from(italic);
        let face = self.interface_faces[at].or_else(|| {
            let source = Source::from(self.interface[at].clone());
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
    pub fn interface(&mut self, asked: Asked) -> u16 {
        let source = Source::from(self.interface[usize::from(asked.italic)].clone());
        let mut source = self.relative(&source, asked).unwrap_or(source);
        if let Some(weigh) = self.platform.weigh {
            source.axes.push((*b"wght", weigh(asked.weight)));
        }
        let cut = self.cut_for(&source, asked);
        cut.unwrap_or_else(|| self.blank_cut(asked))
    }

    /// A cut of a font that has no letters.
    fn blank_cut(&mut self, asked: Asked) -> u16 {
        let font = Font::new(BLANK, 0).expect("a font of no tables");
        self.faces.push(Face::new(PathBuf::new(), 0, font));
        self.cut_of(self.faces.len() - 1, PathBuf::new().into(), None, asked)
    }

    /// Whether a cut has the icons.
    pub fn is_of_icons(&self, cut: u16) -> bool {
        self.icon_cut == Some(cut)
    }

    /// The cut that has the icons, which stand on the baseline an em tall, and the glyph of one.
    pub fn icon(&mut self, icon: Icon) -> (u16, u16) {
        let cut = self.icon_cut.unwrap_or_else(|| {
            let cut = self.blank_cut(Asked::default());
            self.cuts[usize::from(cut)].ascent = 1.0;
            cut
        });
        self.icon_cut = Some(cut);
        (cut, self.icons.number(icon))
    }

    /// The cuts for what a text asks of the fonts found so far for others like it.
    pub fn found(&mut self, asked: Asked) -> Vec<u16> {
        let sources = self.found.iter().filter(|found| found.asked == asked);
        let sources: Vec<Source> = sources.map(|found| found.source.clone()).collect();
        let cuts = sources
            .iter()
            .filter_map(|source| self.cut_for(source, asked));
        cuts.collect()
    }

    /// Finds the fonts for what of a text none of some cuts has, and gives up on what no font has.
    pub fn find(&mut self, letters: &[&str], text: &str, asked: Asked, cuts: &mut Vec<u16>) {
        if let Some(locate) = self.platform.locate {
            let size = (asked.size > 0).then(|| f32::from(asked.size));
            for source in locate(text, asked.weight, asked.italic, size) {
                self.add(source, asked, cuts);
            }
        }
        let missing = |fonts: &Self, cuts: &[u16]| {
            let letters = letters.iter().copied();
            let missing = letters.filter(|letter| fonts.choose(cuts, letter).is_none());
            missing.collect::<Vec<_>>()
        };
        if let Some(installed) = self.platform.installed {
            let left = missing(self, cuts);
            if !left.is_empty() {
                for source in search(&installed(), left, asked) {
                    self.add(source, asked, cuts);
                }
            }
        }
        for letter in missing(self, cuts) {
            self.given_up.insert(letter.into());
        }
    }

    /// Adds the cut of a font to the ones a style looks in, for others that ask the same as well.
    fn add(&mut self, source: Source, asked: Asked, cuts: &mut Vec<u16>) {
        let Some(cut) = self.cut_for(&source, asked) else {
            return;
        };
        if !cuts.contains(&cut) {
            cuts.push(cut);
            self.found.push(Found { asked, source });
        }
    }

    /// The first of some cuts to have all of a letter, or to have it in color when it asks for it.
    pub fn choose(&self, cuts: &[u16], letter: &str) -> Option<u16> {
        let has = |cut: &&u16| has(&self.cut(**cut).font, letter);
        let in_color = letter.contains(IN_COLOR);
        let colored = |cut: &&u16| !in_color || self.cut(**cut).colors != Colors::None;
        cuts.iter().filter(colored).find(has).copied()
    }

    /// Whether no font has a letter, as was found out before.
    pub fn gave_up(&self, letter: &str) -> bool {
        self.given_up.contains(letter)
    }

    /// The top above the baseline and the thickness, in ems, of a line under letters and of one
    /// through them, as the font has them.
    pub fn bars(&self, cut: u16) -> [[f32; 2]; 2] {
        let font = &self.cut(cut).font;
        let (metrics, em) = (font.style_metrics(), f32::from(font.units_per_em().max(1)));
        let bars = [
            (metrics.underline, [-0.1, 0.05]),
            (metrics.strike_through, [0.3, 0.05]),
        ];
        bars.map(|(bar, unless)| {
            let told = bar.map(|bar| [bar.position, bar.thickness].map(|side| side.to_f32() / em));
            told.filter(|[_, thick]| *thick > 0.0).unwrap_or(unless)
        })
    }

    /// The size in points a glyph is drawn at in text of another.
    pub fn drawn_size(&self, cut: u16, size: f32) -> f32 {
        self.emoji_at(cut, size).map_or(size, |[drawn, _]| drawn)
    }

    /// How large the platform draws a font with its emoji, and how far under the baseline.
    fn emoji_at(&self, cut: u16, size: f32) -> Option<[f32; 2]> {
        let emoji = (self.platform.emoji).filter(|_| self.cut(cut).is_apple_emoji)?;
        Some(emoji(size))
    }

    /// How a font sets a glyph in text of a size in points: its advance and its offset, in ems.
    pub fn set(&self, cut: u16, advance: f32, [right, up]: [f32; 2], size: f32) -> [f32; 3] {
        let tracking = if advance > 0.0 {
            self.tracking(cut, size)
        } else {
            0.0
        };
        let Some([drawn, sunk]) = self.emoji_at(cut, size) else {
            return [advance + tracking, right, up];
        };
        [
            ((advance + tracking) * drawn).round() / size,
            right + BESIDE_EMOJI * tracking * drawn / size,
            up - sunk / size,
        ]
    }

    /// What a font spreads its glyphs by at a size in points, in ems.
    pub fn tracking(&self, cut: u16, size: f32) -> f32 {
        spread_at(&self.faces[usize::from(self.cut(cut).face)].tracks, size)
    }

    /// Sets a run of a word, whose glyphs come in the order of the text; tells if any is missing.
    pub fn shape(
        &mut self,
        word: &str,
        run: &Run,
        rtl: bool,
        features: &[Feature],
        out: &mut Vec<Shaped>,
    ) -> bool {
        let direction = match rtl {
            true => Direction::RightToLeft,
            false => Direction::LeftToRight,
        };
        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.push_str(&word[run.bytes.clone()]);
        buffer.set_pre_context(&word[..run.bytes.start]);
        buffer.set_post_context(&word[run.bytes.end..]);
        buffer.set_direction(direction);
        buffer.set_script(run.script);
        let Cut { font, plans, .. } = &mut self.cuts[usize::from(run.cut)];
        let key = ShapePlanKey::new(font, run.script, direction).features(features);
        let plan = plans.iter().position(|plan| key.matches(plan));
        let plan = plan.unwrap_or_else(|| {
            let plan = ShapePlan::new(font, direction, run.script, None, features);
            plans.push(plan);
            plans.len() - 1
        });
        let options = ShapeOptions::new()
            .plan(Some(&plans[plan]))
            .features(features);
        if harfrust::shape(&ShaperFont::new(font), buffer, options).is_err() {
            return true;
        }
        let em = f32::from(font.units_per_em());
        let ems = |units: i32| units as f32 / em;
        let glyphs = buffer.glyph_infos().iter().zip(buffer.glyph_positions());
        let mut misses = false;
        let shaped = glyphs.map(|(glyph, at)| {
            let id = u16::try_from(glyph.glyph_id).unwrap_or(0);
            misses |= id == 0;
            Shaped {
                id,
                cut: run.cut,
                start: run.bytes.start + glyph.cluster as usize,
                advance: ems(at.x_advance),
                offset: [ems(at.x_offset), ems(at.y_offset)],
            }
        });
        match rtl {
            true => out.extend(shaped.rev()),
            false => out.extend(shaped),
        }
        misses
    }

    /// Draws the outline of a glyph at a size in pixels; what the font alone cannot, the platform.
    pub fn draw(&self, cut: u16, glyph: u16, size: f32, map: Affine, pen: &mut Rasterizer) {
        if self.is_of_icons(cut) {
            let [across, _] = map.apply([0.0; 2]);
            return self.icons.draw(glyph, size, across, pen);
        }
        let cut = self.cut(cut);
        let width = if cut.thickened { size * THICKER } else { 0.0 };
        pen.begin(map.after(&Affine::translate([width / 2.0; 2])));
        if let Some(outline) = cut.font.outline_glyphs().get(GlyphId::from(glyph)) {
            let options = DrawOptions::new().with_ppem(Some(size));
            let kept = cut.thickened.then(Vec::new);
            let mut told = Outline { pen, kept };
            let drawn = outline.draw(&options, DrawMemory::Scratch, &mut told);
            let Outline { pen, kept } = told;
            if drawn.is_err() {
                pen.begin(map);
            } else if let Some(steps) = kept {
                let around = Stroke {
                    width,
                    ..Stroke::default()
                };
                pen.end(false, 1.0);
                stroke(&steps, around, TOLERANCE, &mut |step| pen.take(step));
                pen.end(false, 1.0);
            }
        } else if let Some(outline) = self.platform.outline {
            pen.begin(map.after(&Affine::scale(size)));
            outline(&cut.source, glyph, &mut |step| pen.take(step));
        }
    }

    /// The cut of the font a source names for what a text asks, made the first time.
    fn cut_for(&mut self, source: &Source, asked: Asked) -> Option<u16> {
        let (face, instance) = self.open(source)?;
        Some(self.cut_of(usize::from(face), source.clone(), instance, asked))
    }

    fn cut_of(&mut self, at: usize, source: Source, instance: Option<u32>, asked: Asked) -> u16 {
        let face = &self.faces[at];
        let is_named = matches!(source.which, Which::Name(_));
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
                source: Source { axes, ..source },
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
    fn open(&mut self, source: &Source) -> Option<(u16, Option<u32>)> {
        let opened = |faces: &[Face], index: u32| {
            let is_it = |face: &Face| face.index == index && face.file == source.file;
            faces.iter().position(is_it)
        };
        let known = match source.which {
            Which::Index(index) => opened(&self.faces, index),
            Which::Name(_) => None,
        };
        let (face, instance) = match known {
            Some(face) => (face, None),
            None => {
                let bytes = aratu_fonts::map(&source.file).ok()?;
                let (index, font, instance) = named(&bytes, &source.which)?;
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
    fn relative(&mut self, source: &Source, asked: Asked) -> Option<Source> {
        self.platform.installed?;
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

/// The script of a letter; `None` for one that many share, as a digit or a mark.
pub(crate) fn script_of(letter: &str) -> Option<Script> {
    let mut scripts = letter
        .chars()
        .map(|part| harfrust::unicode::script(u32::from(part)));
    scripts.find(|script| ![Script::COMMON, Script::INHERITED, Script::UNKNOWN].contains(script))
}

/// Which font of a file is told, and which of its instances when it is told by the name of one.
fn named(bytes: &Bytes, which: &Which) -> Option<(u32, Font, Option<u32>)> {
    let name = match which {
        Which::Index(index) => return Some((*index, Font::new(bytes.clone(), *index)?, None)),
        Which::Name(name) => name,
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

/// The fonts of a file, each with where it is.
fn fonts_of(file: &Path) -> Vec<(Source, Font)> {
    let Ok(bytes) = aratu_fonts::map(file) else {
        return Vec::new();
    };
    let font = |index: u32| {
        let source = Source {
            which: Which::Index(index),
            ..Source::from(file.to_path_buf())
        };
        Font::new(bytes.clone(), index).map(|font| (source, font))
    };
    (0..).map_while(font).collect()
}

/// The fonts with the most letters of some, the nearest to what is asked, until no other has any.
fn search(files: &[PathBuf], mut letters: Vec<&str>, asked: Asked) -> Vec<Source> {
    let mut found = Vec::new();
    while !letters.is_empty() {
        let fonts = files
            .iter()
            .flat_map(|file| fonts_of(file))
            .filter_map(|(source, font)| {
                let had = letters.iter().filter(|letter| has(&font, letter)).count();
                (had > 0).then(|| ((letters.len() - had, distance(&font, asked)), source, font))
            });
        let Some((_, source, font)) = fonts.min_by_key(|(rank, ..)| *rank) else {
            break;
        };
        letters.retain(|letter| !has(&font, letter));
        found.push(source);
    }
    found
}

/// The weight a font has that is the nearest to one.
fn weight_near(font: &Font, wanted: f32) -> f32 {
    match font.axes().get_by_tag(WEIGHT) {
        Some(axis) => wanted.clamp(axis.min_value(), axis.max_value()),
        None => font.default_attributes().weight.value(),
    }
}

/// Whether a bold weight is asked of a font that has none.
fn has_no_bold(font: &Font, weight: u16) -> bool {
    let wanted = f32::from(weight);
    let nearest = weight_near(font, wanted);
    wanted >= BOLD && nearest < BOLD && wanted - nearest >= LIGHTER
}

/// How unlike what is asked a font is.
fn distance(font: &Font, asked: Asked) -> u32 {
    let is = font.default_attributes();
    let wanted = f32::from(asked.weight);
    let is_other_slant = (is.style != Style::Normal) != asked.italic;
    let width = (is.width.percentage() - 100.0).abs();
    let away = (weight_near(font, wanted) - wanted).abs() + 10.0 * width;
    away as u32 + 1_000 * u32::from(is_other_slant)
}

/// Whether a font has all that shows of a letter.
fn has(font: &Font, letter: &str) -> bool {
    let map = font.charmap();
    let mut shown = letter.chars().filter(|part| !is_unseen(*part));
    shown.all(|part| map.map_unicode(part).is_some())
}

/// Whether a font is not asked for a character: it joins others, sets a direction or is a control.
pub(crate) fn is_unseen(part: char) -> bool {
    part.is_control()
        || matches!(part,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// The size in points the shaper takes a text to have, when it spreads glyphs as their font asks.
const UNTOLD: f32 = 12.0;

/// A table of a font file, which stays mapped as long as the table is used.
struct Table {
    bytes: Bytes,
    at: Range<usize>,
}

impl AsRef<[u8]> for Table {
    fn as_ref(&self) -> &[u8] {
        &(*self.bytes).as_ref()[self.at.clone()]
    }
}

/// A font the shaper does not see the tracks of: it would spread its glyphs whatever their size.
fn without_tracks(bytes: &Bytes, index: u32) -> Option<Font> {
    let font = FontRef::from_index((**bytes).as_ref(), index).ok()?;
    let records = font.table_directory().table_records().iter();
    let tables = records.map(|table| {
        let start = table.offset() as usize;
        (table.tag(), start..start + table.length() as usize)
    });
    let tables: Vec<_> = tables.filter(|(tag, _)| *tag != TRACKS).collect();
    let bytes = bytes.clone();
    let table = move |tag: Tag| {
        let (_, at) = tables.iter().find(|(own, _)| *own == tag)?;
        let (bytes, at) = (bytes.clone(), at.clone());
        (*bytes).as_ref().get(at.clone())?;
        Some(Blob::Shared(Arc::new(Table { bytes, at })))
    };
    Font::new(TableFunction::new(Arc::new(table)), 0)
}

/// What some tracks spread glyphs by at a size, between the ones for the sizes around it.
fn spread_at(tracks: &[[f32; 2]], size: f32) -> f32 {
    let after = tracks.partition_point(|[at, _]| *at < size);
    let below = after.checked_sub(1).map(|at| tracks[at]);
    match (below, tracks.get(after).copied()) {
        (Some([from, low]), Some([to, high])) => low + (high - low) * (size - from) / (to - from),
        (Some([_, spread]), None) | (None, Some([_, spread])) => spread,
        (None, None) => 0.0,
    }
}

/// How much a font spreads its glyphs at each size it names, in ems, in its normal track.
fn tracks(font: &Font) -> Option<Vec<[f32; 2]>> {
    let table = font.tables().trak().ok()?;
    let across = table.horiz()?.ok()?;
    let data = table.offset_data();
    let sizes = across.size_table(data)?;
    let tracks = across.track_table();
    let normal = tracks.iter().find(|track| track.track() == Fixed::ZERO);
    let normal = normal.or(tracks.first())?;
    let spreads = normal.per_size_values(data, across.n_sizes())?;
    let em = f32::from(font.units_per_em());
    let pairs = sizes.iter().zip(spreads);
    Some(
        pairs
            .map(|(size, spread)| [size.get().to_f32(), f32::from(spread.get()) / em])
            .collect(),
    )
}
