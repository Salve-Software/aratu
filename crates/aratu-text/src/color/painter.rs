//! Paints the layers of a glyph over one another.

use aratu_vector::{Affine, ColorStops, Rasterizer, Shader, Spread};
use read_fonts::model::Font;
use read_fonts::model::glyph::color::{Brush, Color, ColorStop, CompositeMode, Extend, PaintSink};
use read_fonts::types::{BoundingBox, GlyphId, Matrix};

use super::blending::composite;
use super::{FOREGROUND, LARGEST_SIDE, Rgba, affine, outline, outline_box, place};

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

/// How much of each pixel of an area a clip lets through, cut by the clips around it.
struct Clip {
    area: Area,
    coverage: Vec<u8>,
}

fn straight(color: &Color) -> Rgba {
    [color.red, color.green, color.blue, color.alpha].map(|channel| f32::from(channel) / 255.0)
}

/// The layers being painted, the last of them over the ones before it once it ends.
pub(super) struct Painter<'a> {
    font: &'a Font,
    rasterizer: Rasterizer,
    palette: Vec<Rgba>,
    transforms: Vec<Affine>,
    clips: Vec<Clip>,
    layers: Vec<(Vec<Rgba>, CompositeMode)>,
    width: usize,
    height: usize,
}

impl<'a> Painter<'a> {
    /// One with nothing painted yet, in the first palette of the font, with a map to its pixels.
    pub(super) fn new(font: &'a Font, pixels: Affine, [width, height]: [usize; 2]) -> Self {
        let palette = font.palettes().get(0);
        let palette = palette.map(|palette| palette.colors().iter().map(straight).collect());
        Self {
            font,
            rasterizer: Rasterizer::default(),
            palette: palette.unwrap_or_default(),
            transforms: vec![pixels],
            clips: Vec::new(),
            layers: vec![(vec![[0.0; 4]; width * height], CompositeMode::SrcOver)],
            width,
            height,
        }
    }

    /// The colors of its pixels, once all is painted.
    pub(super) fn finish(mut self) -> Vec<Rgba> {
        self.layers.swap_remove(0).0
    }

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

    /// Lets through only what is inside of the outline drawn last, too.
    fn cut(&mut self) {
        let outer = self.area();
        let nothing = Area {
            right: outer.left,
            bottom: outer.top,
            ..outer
        };
        let Some(mask) = self.rasterizer.mask(LARGEST_SIDE) else {
            self.clips.push(Clip {
                area: nothing,
                coverage: Vec::new(),
            });
            return;
        };
        let side = |from: i32, size: u32, low: usize, high: usize| {
            let from = i64::from(from);
            let to = (from + i64::from(size)).clamp(low as i64, high as i64) as usize;
            (from.clamp(low as i64, high as i64) as usize, to)
        };
        let (left, right) = side(mask.left, mask.width, outer.left, outer.right);
        let (top, bottom) = side(mask.top, mask.height, outer.top, outer.bottom);
        let area = Area {
            left,
            top,
            right,
            bottom,
        };
        let mut coverage = Vec::with_capacity(area.width() * area.height());
        for row in top..bottom {
            let start = (row as i64 - i64::from(mask.top)) as usize * mask.width as usize;
            let from = start + (left as i64 - i64::from(mask.left)) as usize;
            let drawn = &mask.texels[from..from + area.width()];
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

    fn color_line(&self, stops: &[ColorStop], extend: Extend) -> ColorStops {
        let color = |stop: &ColorStop| self.color(stop.palette_index, stop.alpha);
        ColorStops {
            stops: stops
                .iter()
                .map(|stop| (stop.offset, color(stop)))
                .collect(),
            spread: match extend {
                Extend::Repeat => Spread::Repeat,
                Extend::Reflect => Spread::Reflect,
                _ => Spread::Pad,
            },
        }
    }
}

impl PaintSink for Painter<'_> {
    fn push_transform(&mut self, transform: Matrix<f32>) {
        let combined = self.transform().after(&affine(&transform));
        self.transforms.push(combined);
    }

    fn pop_transform(&mut self) {
        self.transforms.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let map = self.transform();
        outline(self.font, glyph, &map, &mut self.rasterizer);
        self.cut();
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        let map = self.transform();
        outline_box(&clip_box, &map, &mut self.rasterizer);
        self.cut();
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
                let line = self.color_line(color_stops, extend);
                match Shader::linear(place(p0), place(p1), line) {
                    Some(shader) => shader,
                    None => return,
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
                circles: [(place(c0), r0), (place(c1), r1)],
                line: self.color_line(color_stops, extend),
            },
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => Shader::Sweep {
                center: place(c0),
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
            let color = shader.color_at(inverse.apply([column as f32 + 0.5, row as f32 + 0.5]));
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
