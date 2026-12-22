//! An interface font that changes its shapes and its spacing with size, as San Francisco does.

use std::sync::Arc;

use cosmic_text::{Font, FontSystem, SwashContent, SwashImage, fontdb, harfrust};
use skrifa::instance::{Location, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::types::Fixed;
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};
use zeno::{Angle, Command, Mask, Origin, PathBuilder, Transform, Vector};

const OPTICAL_SIZE: Tag = Tag::new(b"opsz");
const WEIGHT: Tag = Tag::new(b"wght");
/// How far cosmic-text leans a face that has no italic, in degrees.
const LEAN: f32 = 14.0;
/// Letters whose spacing stands for that of any text.
const SAMPLE: &str = "etaoinshrdlu";

/// The font at a weight and an optical size, for shaping words and for drawing glyphs.
struct Cut {
    weight: u16,
    size: u16,
    shaping: harfrust::ShaperInstance,
    drawing: Location,
    plan: Option<harfrust::ShapePlan>,
}

/// The font, the sizes it has shapes for, and how much its glyphs are spread at each size.
pub(crate) struct Optical {
    font: Arc<Font>,
    face: u32,
    sizes: [f32; 2],
    tracks: Vec<[f32; 2]>,
    shaper: harfrust::ShaperData,
    cuts: Vec<Cut>,
    buffer: Option<harfrust::UnicodeBuffer>,
}

/// A glyph as shaped, with advance and offsets in ems, and the byte its cluster starts at.
pub(crate) struct Shaped {
    pub id: u16,
    pub start: usize,
    pub advance: f32,
    pub offset: [f32; 2],
}

impl Optical {
    /// The first font loaded, when it has an axis for its size.
    pub fn open(fonts: &mut FontSystem) -> Option<Self> {
        let face = fonts.db().faces().next()?;
        let (id, index) = (face.id, face.index);
        let font = fonts.get_font(id, fontdb::Weight::NORMAL)?;
        let read = FontRef::from_index(font.data(), index).ok()?;
        let axis = read.axes().get_by_tag(OPTICAL_SIZE)?;
        let sizes = [axis.min_value(), axis.max_value()];
        let tracks = tracks(&read).unwrap_or_default();
        let shaper = harfrust::ShaperData::new(&shaped_by(&font, index)?);
        Some(Self {
            sizes,
            tracks,
            shaper,
            face: index,
            font,
            cuts: Vec::new(),
            buffer: None,
        })
    }

    pub fn font(&self) -> &Font {
        &self.font
    }

    /// The cut for text of a weight at a size in points, made the first time.
    pub fn cut(&mut self, weight: u16, size: f32) -> Option<u16> {
        let size = size.clamp(self.sizes[0], self.sizes[1]).round() as u16;
        let known = |cut: &Cut| (cut.weight, cut.size) == (weight, size);
        let at = match self.cuts.iter().position(known) {
            Some(at) => at,
            None => {
                let axes = [(WEIGHT, f32::from(weight)), (OPTICAL_SIZE, f32::from(size))];
                let read = FontRef::from_index(self.font.data(), self.face).ok()?;
                let drawing = read.axes().location(axes);
                let coords = drawing.coords().iter();
                let coords =
                    coords.map(|coord| harfrust::NormalizedCoord::from_bits(coord.to_bits()));
                let shaped = shaped_by(&self.font, self.face)?;
                self.cuts.push(Cut {
                    weight,
                    size,
                    shaping: harfrust::ShaperInstance::from_coords(&shaped, coords),
                    drawing,
                    plan: None,
                });
                self.cuts.len() - 1
            }
        };
        u16::try_from(at).ok()
    }

    /// What the font adds after each glyph at a size in points, in ems.
    pub fn tracking(&self, size: f32) -> f32 {
        let after = self.tracks.partition_point(|[at, _]| *at < size);
        let below = after.checked_sub(1).map(|at| self.tracks[at]);
        match (below, self.tracks.get(after).copied()) {
            (Some([from, low]), Some([to, high])) => {
                low + (high - low) * (size - from) / (to - from)
            }
            (Some([_, spread]), None) | (None, Some([_, spread])) => spread,
            (None, None) => 0.0,
        }
    }

    /// Shapes a word, left to right; `None` when the font has no glyph for some of it.
    pub fn shape(
        &mut self,
        cut: u16,
        word: &str,
        asked: &[harfrust::Feature],
    ) -> Option<Vec<Shaped>> {
        let cut = &mut self.cuts[usize::from(cut)];
        let shaped = shaped_by(&self.font, self.face)?;
        let shaper = self
            .shaper
            .shaper(&shaped)
            .instance(Some(&cut.shaping))
            .build();
        let untracked = harfrust::Feature::new(harfrust::Tag::new(b"trak"), 0, ..);
        let mut features = vec![untracked];
        features.extend_from_slice(asked);
        let mut buffer = self.buffer.take().unwrap_or_default();
        buffer.push_str(word);
        buffer.set_direction(harfrust::Direction::LeftToRight);
        buffer.guess_segment_properties();
        let (script, language) = (buffer.script(), buffer.language());
        let key = harfrust::ShapePlanKey::new(Some(script), harfrust::Direction::LeftToRight)
            .features(&features)
            .instance(Some(&cut.shaping))
            .language(language.as_ref());
        if !cut.plan.as_ref().is_some_and(|plan| key.matches(plan)) {
            cut.plan = Some(harfrust::ShapePlan::new(
                &shaper,
                harfrust::Direction::LeftToRight,
                Some(script),
                language.as_ref(),
                &features,
            ));
        }
        let glyphs = shaper.shape_with_plan(cut.plan.as_ref()?, buffer, &features);
        let em = shaper.units_per_em() as f32;
        let ems = |units: i32| units as f32 / em;
        let pairs = glyphs.glyph_infos().iter().zip(glyphs.glyph_positions());
        let whole = glyphs.glyph_infos().iter().all(|glyph| glyph.glyph_id != 0);
        let word = whole.then(|| {
            let glyph = |(info, at): (&harfrust::GlyphInfo, &harfrust::GlyphPosition)| {
                Some(Shaped {
                    id: u16::try_from(info.glyph_id).ok()?,
                    start: info.cluster as usize,
                    advance: ems(at.x_advance),
                    offset: [ems(at.x_offset), ems(at.y_offset)],
                })
            };
            pairs.map(glyph).collect::<Option<Vec<_>>>()
        });
        self.buffer = Some(glyphs.clear());
        word.flatten()
    }

    /// How much wider letters are than in the shapes the font has with no size told, in ems.
    pub fn widening(&mut self, cut: u16) -> f32 {
        let read = FontRef::from_index(self.font.data(), self.face);
        let Ok(read) = read else { return 0.0 };
        let cut = &self.cuts[usize::from(cut)];
        let weight = f32::from(cut.weight);
        let plain = read.axes().location([(WEIGHT, weight)]);
        let across = |location: &Location| {
            let metrics = read.glyph_metrics(Size::new(1.0), location);
            let letters = SAMPLE
                .chars()
                .filter_map(|letter| read.charmap().map(letter));
            letters
                .filter_map(|glyph| metrics.advance_width(glyph))
                .sum::<f32>()
        };
        (across(&cut.drawing) - across(&plain)) / SAMPLE.len() as f32
    }

    /// The coverage of a glyph at a size in pixels, `[x, y]` of a pixel from the pen.
    pub fn draw(
        &self,
        cut: u16,
        glyph: u16,
        size: f32,
        [x, y]: [f32; 2],
        leaning: bool,
    ) -> Option<SwashImage> {
        let read = FontRef::from_index(self.font.data(), self.face).ok()?;
        let outline = read.outline_glyphs().get(GlyphId::from(glyph))?;
        let location = &self.cuts[usize::from(cut)].drawing;
        let settings = DrawSettings::unhinted(Size::new(size), location);
        let mut path = Path(Vec::new());
        outline.draw(settings, &mut path).ok()?;
        let offset = Vector::new(x, y);
        let lean = Transform::skew(Angle::from_degrees(LEAN), Angle::from_degrees(0.0));
        let mut mask = Mask::new(path.0.as_slice());
        mask.origin(Origin::BottomLeft)
            .offset(offset)
            .render_offset(offset);
        if leaning {
            mask.transform(Some(lean));
        }
        mask.inspect(|_, _, _| {});
        let (data, placement) = mask.render();
        let mut image = SwashImage::new();
        image.content = SwashContent::Mask;
        image.placement = placement;
        image.data = data;
        Some(image)
    }
}

fn shaped_by(font: &Font, face: u32) -> Option<harfrust::FontRef<'_>> {
    harfrust::FontRef::from_index(font.data(), face).ok()
}

/// How much the font spreads its glyphs at each size it names, in ems, in its normal track.
fn tracks(font: &FontRef) -> Option<Vec<[f32; 2]>> {
    let table = font.trak().ok()?;
    let across = table.horiz()?.ok()?;
    let data = table.offset_data();
    let sizes = across.size_table(data)?;
    let normal = across.track_table().iter();
    let normal = normal
        .into_iter()
        .find(|track| track.track() == Fixed::ZERO)?;
    let spreads = normal.per_size_values(data, across.n_sizes())?;
    let em = f32::from(font.head().ok()?.units_per_em());
    let pairs = sizes.iter().zip(spreads);
    Some(
        pairs
            .map(|(size, spread)| [size.get().to_f32(), f32::from(spread.get()) / em])
            .collect(),
    )
}

/// An outline as the rasterizer takes it, up being up.
struct Path(Vec<Command>);

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        PathBuilder::move_to(&mut self.0, [x, y]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        PathBuilder::line_to(&mut self.0, [x, y]);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        PathBuilder::quad_to(&mut self.0, [cx, cy], [x, y]);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        PathBuilder::curve_to(&mut self.0, [cx0, cy0], [cx1, cy1], [x, y]);
    }

    fn close(&mut self) {
        PathBuilder::close(&mut self.0);
    }
}
