//! Paints color glyphs that fonts keep as layers of filled outlines (`COLR`), which is how the
//! emoji font of current Android versions keeps them.

use skrifa::color::{Brush, ColorPainter, ColorStop, CompositeMode, Extend, Transform};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::types::{BoundingBox, GlyphId, Point};
use skrifa::{FontRef, MetadataProvider};
use zeno::{Command, Mask, Vector};

/// The largest side of a painted glyph, in pixels.
const LARGEST_SIDE: f32 = 4096.0;
/// The palette entry that stands for the color of the text; painted black.
const FOREGROUND: u16 = 0xFFFF;

type Rgba = [f32; 4];

/// Premultiplied RGBA texels, with the pixels from the pen to their left edge and from the
/// baseline up to their top edge.
#[derive(Debug, PartialEq)]
pub(crate) struct Painted {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub texels: Vec<u8>,
}

/// Paints `glyph` at `size` pixels per em; `None` when the font keeps no layers for it.
pub(crate) fn paint(data: &[u8], face: u32, glyph: u16, size: f32) -> Option<Painted> {
    let font = FontRef::from_index(data, face).ok()?;
    let color = font.color_glyphs().get(GlyphId::from(glyph))?;
    let location = LocationRef::default();
    let units = font.metrics(Size::unscaled(), location).units_per_em;
    let scale = size / f32::from(units.max(1));
    let bounds = match color.bounding_box(location, Size::unscaled()) {
        Some(bounds) => bounds,
        None => {
            let mut extent = Extent {
                font: &font,
                transforms: vec![Affine::IDENTITY],
                bounds: None,
            };
            color.paint(location, &mut extent).ok()?;
            extent.bounds?
        }
    };
    let left = (bounds.x_min * scale).floor();
    let top = (bounds.y_max * scale).ceil();
    let width = (bounds.x_max * scale).ceil() - left;
    let height = top - (bounds.y_min * scale).floor();
    let sides = 1.0..=LARGEST_SIDE;
    if !sides.contains(&width) || !sides.contains(&height) {
        return None;
    }

    let palettes = font.color_palettes();
    let palette = palettes.get(0);
    let mut painter = Painter {
        font: &font,
        palette: palette
            .as_ref()
            .map(|palette| palette.colors().iter().map(straight).collect())
            .unwrap_or_default(),
        transforms: vec![Affine([scale, 0.0, 0.0, -scale, -left, top])],
        clips: Vec::new(),
        layers: vec![(
            vec![[0.0; 4]; (width * height) as usize],
            CompositeMode::SrcOver,
        )],
        width: width as usize,
        height: height as usize,
    };
    color.paint(location, &mut painter).ok()?;
    let (texels, _) = painter.layers.swap_remove(0);
    Some(Painted {
        width: width as u32,
        height: height as u32,
        left: left as i32,
        top: top as i32,
        texels: texels.iter().flat_map(|texel| quantized(*texel)).collect(),
    })
}

fn straight(color: &skrifa::color::Color) -> Rgba {
    [color.red, color.green, color.blue, color.alpha].map(|channel| f32::from(channel) / 255.0)
}

fn quantized(texel: Rgba) -> [u8; 4] {
    let alpha = (texel[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let channel = |value: f32| ((value.max(0.0) * 255.0 + 0.5) as u8).min(alpha);
    [
        channel(texel[0]),
        channel(texel[1]),
        channel(texel[2]),
        alpha,
    ]
}

/// The map `(x, y)` to `(a x + c y + e, b x + d y + f)`, as `[a, b, c, d, e, f]`.
#[derive(Clone, Copy, Debug)]
struct Affine([f32; 6]);

impl Affine {
    const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }

    /// `inner` first, then `self`.
    fn after(&self, inner: &Transform) -> Self {
        let [a, b, c, d, ..] = self.0;
        let [ia, ib, ic, id] = [inner.xx, inner.yx, inner.xy, inner.yy];
        let [x, y] = self.apply(inner.dx, inner.dy);
        Self([
            a * ia + c * ib,
            b * ia + d * ib,
            a * ic + c * id,
            b * ic + d * id,
            x,
            y,
        ])
    }

    fn inverse(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let determinant = a * d - b * c;
        if determinant.abs() <= f32::EPSILON {
            return None;
        }
        let [ia, ib, ic, id] = [d, -b, -c, a].map(|value| value / determinant);
        Some(Self([
            ia,
            ib,
            ic,
            id,
            -(ia * e + ic * f),
            -(ib * e + id * f),
        ]))
    }
}

/// Collects an outline as path commands, each point mapped through an affine.
struct Pen<'a> {
    map: &'a Affine,
    commands: Vec<Command>,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Vector {
        let [x, y] = self.map.apply(x, y);
        Vector::new(x, y)
    }
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let point = self.at(x, y);
        self.commands.push(Command::MoveTo(point));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let point = self.at(x, y);
        self.commands.push(Command::LineTo(point));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (control, point) = (self.at(cx, cy), self.at(x, y));
        self.commands.push(Command::QuadTo(control, point));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let controls = (self.at(cx0, cy0), self.at(cx1, cy1));
        let point = self.at(x, y);
        self.commands
            .push(Command::CurveTo(controls.0, controls.1, point));
    }

    fn close(&mut self) {
        self.commands.push(Command::Close);
    }
}

fn outline(font: &FontRef<'_>, glyph: GlyphId, map: &Affine) -> Vec<Command> {
    let mut pen = Pen {
        map,
        commands: Vec::new(),
    };
    if let Some(outline) = font.outline_glyphs().get(glyph) {
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        let _ = outline.draw(settings, &mut pen);
    }
    pen.commands
}

fn box_path(area: &BoundingBox<f32>, map: &Affine) -> Vec<Command> {
    let corners = [
        (area.x_min, area.y_min),
        (area.x_min, area.y_max),
        (area.x_max, area.y_max),
        (area.x_max, area.y_min),
    ];
    let mut path = Vec::with_capacity(5);
    for (index, (x, y)) in corners.into_iter().enumerate() {
        let [x, y] = map.apply(x, y);
        let point = Vector::new(x, y);
        path.push(match index {
            0 => Command::MoveTo(point),
            _ => Command::LineTo(point),
        });
    }
    path.push(Command::Close);
    path
}

/// The bounds in font units of everything a glyph paints, for one with no clip box.
struct Extent<'a> {
    font: &'a FontRef<'a>,
    transforms: Vec<Affine>,
    bounds: Option<BoundingBox<f32>>,
}

impl Extent<'_> {
    fn include(&mut self, path: &[Command]) {
        let mut add = |point: Vector| {
            let grown = match self.bounds {
                Some(area) => BoundingBox {
                    x_min: area.x_min.min(point.x),
                    y_min: area.y_min.min(point.y),
                    x_max: area.x_max.max(point.x),
                    y_max: area.y_max.max(point.y),
                },
                None => BoundingBox {
                    x_min: point.x,
                    y_min: point.y,
                    x_max: point.x,
                    y_max: point.y,
                },
            };
            self.bounds = Some(grown);
        };
        for command in path {
            match *command {
                Command::MoveTo(point) | Command::LineTo(point) => add(point),
                Command::QuadTo(control, point) => {
                    add(control);
                    add(point);
                }
                Command::CurveTo(first, second, point) => {
                    add(first);
                    add(second);
                    add(point);
                }
                Command::Close => {}
            }
        }
    }

    fn transform(&self) -> Affine {
        *self.transforms.last().expect("the base transform")
    }
}

impl ColorPainter for Extent<'_> {
    fn push_transform(&mut self, transform: Transform) {
        let combined = self.transform().after(&transform);
        self.transforms.push(combined);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let path = outline(self.font, glyph, &self.transform());
        self.include(&path);
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let path = box_path(&clip_box, &self.transform());
        self.include(&path);
    }

    fn pop_clip(&mut self) {}

    fn fill(&mut self, _brush: Brush<'_>) {}

    fn push_layer(&mut self, _composite_mode: CompositeMode) {}

    fn pop_layer(&mut self) {}
}

/// A rectangle of pixels.
#[derive(Clone, Copy)]
struct Area {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl Area {
    fn width(&self) -> usize {
        self.right.saturating_sub(self.left)
    }

    fn height(&self) -> usize {
        self.bottom.saturating_sub(self.top)
    }
}

/// How much of each pixel of an area a clip lets through, already cut by the clips around it;
/// nothing passes outside the area.
struct Clip {
    area: Area,
    coverage: Vec<u8>,
}

struct Painter<'a> {
    font: &'a FontRef<'a>,
    palette: Vec<Rgba>,
    transforms: Vec<Affine>,
    clips: Vec<Clip>,
    layers: Vec<(Vec<Rgba>, CompositeMode)>,
    width: usize,
    height: usize,
}

impl Painter<'_> {
    fn transform(&self) -> Affine {
        *self.transforms.last().expect("the base transform")
    }

    /// The pixels the current clip may let through.
    fn area(&self) -> Area {
        match self.clips.last() {
            Some(clip) => clip.area,
            None => Area {
                left: 0,
                top: 0,
                right: self.width,
                bottom: self.height,
            },
        }
    }

    fn cut(&mut self, path: &[Command]) {
        let (mask, placed) = Mask::new(path).render();
        let outer = self.area();
        let side = |from: i32, size: u32, low: usize, high: usize| {
            let from = i64::from(from);
            let to = (from + i64::from(size)).clamp(low as i64, high as i64) as usize;
            (from.clamp(low as i64, high as i64) as usize, to)
        };
        let (left, right) = side(placed.left, placed.width, outer.left, outer.right);
        let (top, bottom) = side(placed.top, placed.height, outer.top, outer.bottom);
        let area = Area {
            left,
            top,
            right,
            bottom,
        };
        let mut coverage = Vec::with_capacity(area.width() * area.height());
        for row in top..bottom {
            let start = (row as i64 - i64::from(placed.top)) as usize * placed.width as usize;
            let from = start + (left as i64 - i64::from(placed.left)) as usize;
            let drawn = &mask[from..from + area.width()];
            match self.clips.last() {
                Some(clip) => {
                    let at = (row - outer.top) * outer.width() + left - outer.left;
                    let around = &clip.coverage[at..at + area.width()];
                    coverage.extend(drawn.iter().zip(around).map(|(drawn, around)| {
                        ((u16::from(*drawn) * u16::from(*around) + 127) / 255) as u8
                    }));
                }
                None => coverage.extend_from_slice(drawn),
            }
        }
        self.clips.push(Clip { area, coverage });
    }

    /// Calls `mix` with the index of each pixel the clip lets through and how much of it.
    fn covered(clip: Option<&Clip>, area: Area, width: usize, mut mix: impl FnMut(usize, f32)) {
        for row in area.top..area.bottom {
            for column in area.left..area.right {
                let coverage = clip.map_or(255, |clip| {
                    clip.coverage[(row - area.top) * area.width() + column - area.left]
                });
                if coverage > 0 {
                    mix(row * width + column, f32::from(coverage) / 255.0);
                }
            }
        }
    }

    /// A palette entry times `alpha`, premultiplied.
    fn color(&self, index: u16, alpha: f32) -> Rgba {
        let [red, green, blue, opacity] = match index {
            FOREGROUND => [0.0, 0.0, 0.0, 1.0],
            index => self
                .palette
                .get(usize::from(index))
                .copied()
                .unwrap_or_default(),
        };
        let alpha = opacity * alpha;
        [red * alpha, green * alpha, blue * alpha, alpha]
    }

    fn color_line<'s>(&self, stops: &'s [ColorStop], extend: Extend) -> ColorLine<'s> {
        ColorLine {
            colors: stops
                .iter()
                .map(|stop| self.color(stop.palette_index, stop.alpha))
                .collect(),
            stops,
            extend,
        }
    }
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, transform: Transform) {
        let combined = self.transform().after(&transform);
        self.transforms.push(combined);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let path = outline(self.font, glyph, &self.transform());
        self.cut(&path);
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let path = box_path(&clip_box, &self.transform());
        self.cut(&path);
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let shader = match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => Shader::Solid(self.color(palette_index, alpha)),
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => {
                let (x, y) = (p1.x - p0.x, p1.y - p0.y);
                let length = x * x + y * y;
                if length == 0.0 {
                    return;
                }
                Shader::Linear {
                    from: p0,
                    slope: [x / length, y / length],
                    line: self.color_line(color_stops, extend),
                }
            }
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => Shader::Radial {
                circles: [(c0, r0), (c1, r1)],
                line: self.color_line(color_stops, extend),
            },
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => Shader::Sweep {
                center: c0,
                start: start_angle,
                turn: end_angle - start_angle,
                line: self.color_line(color_stops, extend),
            },
        };
        let Some(inverse) = self.transform().inverse() else {
            return;
        };
        let (area, width) = (self.area(), self.width);
        let clip = self.clips.last();
        let Some((layer, _)) = self.layers.last_mut() else {
            return;
        };
        Self::covered(clip, area, width, |index, cover| {
            let (row, column) = (index / width, index % width);
            let color = shader.at(inverse.apply(column as f32 + 0.5, row as f32 + 0.5));
            let keep = 1.0 - color[3] * cover;
            let below = &mut layer[index];
            for channel in 0..4 {
                below[channel] = color[channel] * cover + below[channel] * keep;
            }
        });
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        self.layers
            .push((vec![[0.0; 4]; self.width * self.height], composite_mode));
    }

    fn pop_layer(&mut self) {
        let Some((source, mode)) = self.layers.pop() else {
            return;
        };
        let (area, width) = (self.area(), self.width);
        let clip = self.clips.last();
        let Some((layer, _)) = self.layers.last_mut() else {
            return;
        };
        Self::covered(clip, area, width, |index, cover| {
            let below = &mut layer[index];
            let mixed = composite(mode, source[index], *below);
            for channel in 0..4 {
                below[channel] += (mixed[channel] - below[channel]) * cover;
            }
        });
    }
}

/// A brush in the space its coordinates are in.
enum Shader<'s> {
    Solid(Rgba),
    Linear {
        from: Point<f32>,
        slope: [f32; 2],
        line: ColorLine<'s>,
    },
    Radial {
        circles: [(Point<f32>, f32); 2],
        line: ColorLine<'s>,
    },
    Sweep {
        center: Point<f32>,
        start: f32,
        turn: f32,
        line: ColorLine<'s>,
    },
}

impl Shader<'_> {
    fn at(&self, [x, y]: [f32; 2]) -> Rgba {
        match self {
            Self::Solid(color) => *color,
            Self::Linear { from, slope, line } => {
                line.at((x - from.x) * slope[0] + (y - from.y) * slope[1])
            }
            Self::Radial { circles, line } => {
                radius(circles, x, y).map_or([0.0; 4], |at| line.at(at))
            }
            // Angles run clockwise on a screen whose y grows downwards; glyph space grows upwards.
            Self::Sweep {
                center,
                start,
                turn,
                line,
            } => {
                let angle = (center.y - y)
                    .atan2(x - center.x)
                    .to_degrees()
                    .rem_euclid(360.0);
                match *turn {
                    0.0 => line.at(if angle < *start { 0.0 } else { 1.0 }),
                    turn => line.at((angle - start) / turn),
                }
            }
        }
    }
}

/// Where along the two circles the larger one that passes through the point is, as a two-circle
/// gradient takes it; `None` where no circle passes.
fn radius([(c0, r0), (c1, r1)]: &[(Point<f32>, f32); 2], x: f32, y: f32) -> Option<f32> {
    let (dx, dy, dr) = (c1.x - c0.x, c1.y - c0.y, r1 - r0);
    let (px, py) = (x - c0.x, y - c0.y);
    let a = dx * dx + dy * dy - dr * dr;
    let b = px * dx + py * dy + r0 * dr;
    let c = px * px + py * py - r0 * r0;
    let fits = |at: f32| (r0 + at * dr >= 0.0).then_some(at);
    if a.abs() <= f32::EPSILON * dr * dr {
        return (b != 0.0).then(|| c / (2.0 * b)).and_then(fits);
    }
    let root = b * b - a * c;
    if root < 0.0 {
        return None;
    }
    let root = root.sqrt();
    let (first, second) = ((b + root) / a, (b - root) / a);
    fits(first.max(second)).or_else(|| fits(first.min(second)))
}

/// The colors along a gradient, premultiplied, with their positions from 0 to 1.
struct ColorLine<'s> {
    stops: &'s [ColorStop],
    colors: Vec<Rgba>,
    extend: Extend,
}

impl ColorLine<'_> {
    fn at(&self, at: f32) -> Rgba {
        let at = match self.extend {
            Extend::Repeat => at.rem_euclid(1.0),
            Extend::Reflect => 1.0 - (at.rem_euclid(2.0) - 1.0).abs(),
            _ => at.clamp(0.0, 1.0),
        };
        let after = self.stops.partition_point(|stop| stop.offset <= at);
        let (Some(low), Some(high)) = (
            after
                .checked_sub(1)
                .or(Some(0))
                .filter(|_| !self.stops.is_empty()),
            Some(after).filter(|after| *after < self.stops.len()),
        ) else {
            return self.colors.last().copied().unwrap_or_default();
        };
        let (from, to) = (self.stops[low].offset, self.stops[high].offset);
        let part = match to > from {
            true => ((at - from) / (to - from)).clamp(0.0, 1.0),
            false => 1.0,
        };
        let (from, to) = (self.colors[low], self.colors[high]);
        std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * part)
    }
}

/// Composites premultiplied `source` onto premultiplied `below` as the W3C compositing modes do.
fn composite(mode: CompositeMode, source: Rgba, below: Rgba) -> Rgba {
    let (sa, ba) = (source[3], below[3]);
    let weigh = |ours: f32, theirs: f32| {
        std::array::from_fn(|channel| source[channel] * ours + below[channel] * theirs)
    };
    let blended = |mix: fn(f32, f32) -> f32| {
        let (over, under) = (1.0 - ba, 1.0 - sa);
        std::array::from_fn(|channel| match channel {
            3 => sa + ba * under,
            _ => {
                let color = |of: &Rgba, alpha: f32| match alpha > 0.0 {
                    true => of[channel] / alpha,
                    false => 0.0,
                };
                source[channel] * over
                    + below[channel] * under
                    + sa * ba * mix(color(&below, ba), color(&source, sa))
            }
        })
    };
    match mode {
        CompositeMode::Clear => [0.0; 4],
        CompositeMode::Src => source,
        CompositeMode::Dest => below,
        CompositeMode::DestOver => weigh(1.0 - ba, 1.0),
        CompositeMode::SrcIn => weigh(ba, 0.0),
        CompositeMode::DestIn => weigh(0.0, sa),
        CompositeMode::SrcOut => weigh(1.0 - ba, 0.0),
        CompositeMode::DestOut => weigh(0.0, 1.0 - sa),
        CompositeMode::SrcAtop => weigh(ba, 1.0 - sa),
        CompositeMode::DestAtop => weigh(1.0 - ba, sa),
        CompositeMode::Xor => weigh(1.0 - ba, 1.0 - sa),
        CompositeMode::Plus => weigh(1.0, 1.0).map(|channel: f32| channel.min(1.0)),
        CompositeMode::Screen => blended(|below, source| below + source - below * source),
        CompositeMode::Overlay => blended(|below, source| hard_light(source, below)),
        CompositeMode::Darken => blended(f32::min),
        CompositeMode::Lighten => blended(f32::max),
        CompositeMode::ColorDodge => blended(|below, source| match (below, source) {
            (0.0, _) => 0.0,
            (_, source) if source >= 1.0 => 1.0,
            (below, source) => (below / (1.0 - source)).min(1.0),
        }),
        CompositeMode::ColorBurn => blended(|below, source| match (below, source) {
            (below, _) if below >= 1.0 => 1.0,
            (_, 0.0) => 0.0,
            (below, source) => 1.0 - ((1.0 - below) / source).min(1.0),
        }),
        CompositeMode::HardLight => blended(hard_light),
        CompositeMode::SoftLight => blended(soft_light),
        CompositeMode::Difference => blended(|below, source| (below - source).abs()),
        CompositeMode::Exclusion => blended(|below, source| below + source - 2.0 * below * source),
        CompositeMode::Multiply => blended(|below, source| below * source),
        CompositeMode::HslHue => hsl(source, below, |s, b| {
            lit(saturated(s, saturation(b)), luminosity(b))
        }),
        CompositeMode::HslSaturation => hsl(source, below, |s, b| {
            lit(saturated(b, saturation(s)), luminosity(b))
        }),
        CompositeMode::HslColor => hsl(source, below, |s, b| lit(s, luminosity(b))),
        CompositeMode::HslLuminosity => hsl(source, below, |s, b| lit(b, luminosity(s))),
        _ => weigh(1.0, 1.0 - sa),
    }
}

fn hard_light(below: f32, source: f32) -> f32 {
    match source <= 0.5 {
        true => below * 2.0 * source,
        false => below + (2.0 * source - 1.0) - below * (2.0 * source - 1.0),
    }
}

fn soft_light(below: f32, source: f32) -> f32 {
    if source <= 0.5 {
        return below - (1.0 - 2.0 * source) * below * (1.0 - below);
    }
    let lifted = match below <= 0.25 {
        true => ((16.0 * below - 12.0) * below + 4.0) * below,
        false => below.sqrt(),
    };
    below + (2.0 * source - 1.0) * (lifted - below)
}

type Hue = [f32; 3];

/// Blends the two colors with a non-separable mode and composites the result over `below`.
fn hsl(source: Rgba, below: Rgba, mix: fn(Hue, Hue) -> Hue) -> Rgba {
    let (sa, ba) = (source[3], below[3]);
    let color = |of: Rgba, alpha: f32| -> Hue {
        std::array::from_fn(|channel| match alpha > 0.0 {
            true => of[channel] / alpha,
            false => 0.0,
        })
    };
    let mixed = mix(color(source, sa), color(below, ba));
    std::array::from_fn(|channel| match channel {
        3 => sa + ba * (1.0 - sa),
        _ => source[channel] * (1.0 - ba) + below[channel] * (1.0 - sa) + sa * ba * mixed[channel],
    })
}

fn luminosity([red, green, blue]: Hue) -> f32 {
    0.3 * red + 0.59 * green + 0.11 * blue
}

fn saturation(color: Hue) -> f32 {
    let (low, high) = color
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), channel| {
            (low.min(*channel), high.max(*channel))
        });
    high - low
}

/// `color` with its luminosity set, brought back into range.
fn lit(color: Hue, luminosity_wanted: f32) -> Hue {
    let shift = luminosity_wanted - luminosity(color);
    let moved = color.map(|channel| channel + shift);
    let light = luminosity(moved);
    let (low, high) = moved
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), channel| {
            (low.min(*channel), high.max(*channel))
        });
    moved.map(|channel| {
        let mut channel = channel;
        if low < 0.0 {
            channel = light + (channel - light) * light / (light - low);
        }
        if high > 1.0 {
            channel = light + (channel - light) * (1.0 - light) / (high - light);
        }
        channel
    })
}

/// `color` with its saturation set, keeping the order of its channels.
fn saturated(color: Hue, wanted: f32) -> Hue {
    let low = color.iter().copied().fold(f32::MAX, f32::min);
    let spread = saturation(color);
    match spread > 0.0 {
        true => color.map(|channel| (channel - low) * wanted / spread),
        false => [0.0; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYERS: &[u8] = include_bytes!("../tests/fixtures/layers.ttf");
    const SIDE: u32 = 40;

    const HALVES: u16 = 4;
    const GRADIENT: u16 = 5;
    const RADIAL: u16 = 6;
    const SWEEP: u16 = 7;
    const MASKED: u16 = 8;
    const MOVED: u16 = 9;
    const STACKED: u16 = 10;
    const UNBOXED: u16 = 11;

    fn drawn(glyph: u16) -> Painted {
        paint(LAYERS, 0, glyph, SIDE as f32).expect("a color glyph")
    }

    /// The texel `x` columns from the left and `y` rows from the top, in parts of the side.
    fn texel(painted: &Painted, x: f32, y: f32) -> [u8; 4] {
        let column = (x * painted.width as f32) as usize;
        let row = (y * painted.height as f32) as usize;
        let at = (row * painted.width as usize + column) * 4;
        painted.texels[at..at + 4]
            .try_into()
            .expect("four channels")
    }

    fn near(found: [u8; 4], wanted: [u8; 4]) -> bool {
        found
            .iter()
            .zip(wanted)
            .all(|(found, wanted)| found.abs_diff(wanted) <= 2)
    }

    #[test]
    fn a_glyph_covers_its_clip_box_from_the_pen_and_the_baseline() {
        let halves = drawn(HALVES);
        assert_eq!((halves.width, halves.height), (SIDE, SIDE));
        assert_eq!((halves.left, halves.top), (0, SIDE as i32));
    }

    #[test]
    fn a_translucent_layer_blends_over_the_one_below() {
        let halves = drawn(HALVES);
        assert_eq!(texel(&halves, 0.75, 0.5), [0, 0, 255, 255]);
        assert!(near(texel(&halves, 0.25, 0.5), [128, 0, 128, 255]));
    }

    #[test]
    fn a_linear_gradient_runs_along_its_axis() {
        let gradient = drawn(GRADIENT);
        assert!(near(texel(&gradient, 0.01, 0.5), [252, 0, 3, 255]));
        assert!(near(texel(&gradient, 0.5, 0.01), [126, 0, 129, 255]));
        assert!(near(texel(&gradient, 0.99, 0.99), [3, 0, 252, 255]));
    }

    #[test]
    fn a_radial_gradient_grows_from_its_center() {
        let radial = drawn(RADIAL);
        assert!(near(texel(&radial, 0.5, 0.5), [246, 246, 246, 255]));
        assert_eq!(
            texel(&radial, 0.99, 0.01),
            [0, 0, 0, 255],
            "past the outer circle"
        );
        let halfway = texel(&radial, 0.75, 0.5)[0];
        assert!((110..=145).contains(&halfway), "{halfway}");
    }

    #[test]
    fn a_sweep_gradient_turns_from_the_right_counterclockwise() {
        let sweep = drawn(SWEEP);
        assert!(
            near(texel(&sweep, 0.99, 0.49), [251, 4, 0, 255]),
            "start at the right"
        );
        let above = texel(&sweep, 0.5, 0.01);
        assert!(
            above[0].abs_diff(above[1]) <= 12,
            "halfway to green above: {above:?}"
        );
        assert!(
            near(texel(&sweep, 0.01, 0.49), [4, 251, 0, 255]),
            "green at the left"
        );
        let below = texel(&sweep, 0.5, 0.99);
        assert!(
            below[1].abs_diff(below[2]) <= 12,
            "halfway to blue below: {below:?}"
        );
    }

    #[test]
    fn a_source_in_layer_shows_only_where_the_backdrop_is() {
        let masked = drawn(MASKED);
        assert_eq!(texel(&masked, 0.5, 0.5), [0, 255, 0, 255]);
        assert_eq!(texel(&masked, 0.05, 0.05), [0, 0, 0, 0]);
    }

    #[test]
    fn a_translated_layer_moves_and_is_cut_by_the_clip_box() {
        let moved = drawn(MOVED);
        assert_eq!(texel(&moved, 0.25, 0.5), [0, 0, 0, 0]);
        assert_eq!(texel(&moved, 0.75, 0.5), [0, 255, 0, 255]);
    }

    #[test]
    fn layers_of_version_zero_stack_in_order() {
        let stacked = drawn(STACKED);
        assert_eq!(texel(&stacked, 0.05, 0.05), [255, 0, 0, 255]);
        assert_eq!(texel(&stacked, 0.5, 0.5), [0, 255, 0, 255]);
    }

    #[test]
    fn a_glyph_with_no_clip_box_is_measured_by_what_it_paints() {
        let unboxed = drawn(UNBOXED);
        assert_eq!((unboxed.width, unboxed.height), (SIDE / 2, SIDE / 2));
        assert_eq!((unboxed.left, unboxed.top), (0, (SIDE / 2) as i32));
        assert_eq!(texel(&unboxed, 0.5, 0.5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_glyph_the_font_does_not_color_paints_nothing() {
        assert_eq!(paint(LAYERS, 0, 1, 40.0), None);
    }

    #[test]
    fn porter_duff_modes_weigh_by_alpha() {
        let (source, below) = ([0.5, 0.0, 0.0, 0.5], [0.0, 0.25, 0.0, 0.25]);
        assert_eq!(
            composite(CompositeMode::SrcOver, source, below),
            [0.5, 0.125, 0.0, 0.625]
        );
        assert_eq!(
            composite(CompositeMode::DestOver, source, below),
            [0.375, 0.25, 0.0, 0.625]
        );
        assert_eq!(
            composite(CompositeMode::SrcIn, source, below),
            [0.125, 0.0, 0.0, 0.125]
        );
        assert_eq!(
            composite(CompositeMode::DestOut, source, below),
            [0.0, 0.125, 0.0, 0.125]
        );
        assert_eq!(
            composite(CompositeMode::Xor, source, below),
            [0.375, 0.125, 0.0, 0.5]
        );
        assert_eq!(composite(CompositeMode::Clear, source, below), [0.0; 4]);
    }

    #[test]
    fn blend_modes_mix_opaque_colors_as_specified() {
        let (source, below) = ([0.5, 0.2, 1.0, 1.0], [0.4, 0.8, 0.5, 1.0]);
        let close = |mode, wanted: [f32; 3]| {
            let found = composite(mode, source, below);
            assert_eq!(found[3], 1.0);
            for channel in 0..3 {
                assert!(
                    (found[channel] - wanted[channel]).abs() < 1e-5,
                    "{mode:?}: {found:?} for {wanted:?}"
                );
            }
        };
        close(CompositeMode::Multiply, [0.2, 0.16, 0.5]);
        close(CompositeMode::Screen, [0.7, 0.84, 1.0]);
        close(CompositeMode::Darken, [0.4, 0.2, 0.5]);
        close(CompositeMode::Overlay, [0.4, 0.68, 1.0]);
        close(CompositeMode::Difference, [0.1, 0.6, 0.5]);
        close(CompositeMode::HslLuminosity, {
            let lift = luminosity([0.5, 0.2, 1.0]) - luminosity([0.4, 0.8, 0.5]);
            [0.4 + lift, 0.8 + lift, 0.5 + lift]
        });
    }

    #[test]
    fn a_repeated_and_a_reflected_line_wrap_past_their_ends() {
        let stops = [
            ColorStop {
                offset: 0.0,
                palette_index: 0,
                alpha: 1.0,
            },
            ColorStop {
                offset: 1.0,
                palette_index: 1,
                alpha: 1.0,
            },
        ];
        let line = |extend| ColorLine {
            stops: &stops,
            colors: vec![[1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]],
            extend,
        };
        let close = |found: Rgba, wanted: [f32; 4]| {
            found
                .iter()
                .zip(wanted)
                .all(|(found, wanted)| (found - wanted).abs() < 1e-4)
        };
        assert!(close(line(Extend::Pad).at(1.25), [0.0, 0.0, 1.0, 1.0]));
        assert!(close(line(Extend::Repeat).at(1.25), [0.75, 0.0, 0.25, 1.0]));
        assert!(close(
            line(Extend::Reflect).at(1.25),
            [0.25, 0.0, 0.75, 1.0]
        ));
        assert!(close(
            line(Extend::Reflect).at(-0.25),
            [0.75, 0.0, 0.25, 1.0]
        ));
    }
}
