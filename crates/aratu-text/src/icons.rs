//! Icons, handled as the glyphs of a made-up font.

use aratu_fonts::DrawSymbol;
use aratu_scene::Atlas;
use aratu_vector::{Drawing, Mask, Rasterizer};
use rustc_hash::FxHashMap;

use crate::Weight;

// The lines of SF Symbols are about 1.4 times as thick at 600 as at 400, and 1.6 times at 700.
const WEIGHT_OF_A_LINE_AS_THICK: f32 = 500.0;
const THINNEST: f32 = 0.25;

/// An icon, drawn at the size and in the color of the text around it.
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    source: Source,
    on_android: Option<&'static str>,
    is_filled: bool,
    is_directional: bool,
}

#[derive(Clone, Copy, Debug)]
enum Source {
    Svg(&'static str),
    System(&'static str),
}

impl Icon {
    /// An icon from the text of an SVG file.
    pub const fn new(svg: &'static str) -> Self {
        Self::of(Source::Svg(svg))
    }

    /// An icon of the system, by its name in SF Symbols, with lines as heavy as the text. Only
    /// Apple's systems have them: on others nothing is drawn.
    pub const fn system(name: &'static str) -> Self {
        Self::of(Source::System(name))
    }

    const fn of(source: Source) -> Self {
        Self {
            source,
            on_android: None,
            is_filled: false,
            is_directional: false,
        }
    }

    /// The same icon with another drawing on Android, from the text of an SVG file, for what people there
    /// know in another shape.
    #[must_use]
    pub const fn on_android(mut self, svg: &'static str) -> Self {
        if cfg!(target_os = "android") {
            self.source = Source::Svg(svg);
        } else if cfg!(not(target_os = "ios")) {
            self.on_android = Some(svg);
        }
        self
    }

    pub(crate) fn as_on_android(self) -> Self {
        let source = self.on_android.map_or(self.source, Source::Svg);
        Self { source, ..self }
    }

    /// The same icon with what its lines close filled, as a star that was given. One of the system
    /// is its variant that ends in `.fill`.
    #[must_use]
    pub const fn filled(mut self) -> Self {
        self.is_filled = true;
        self
    }

    /// The same icon for what points along a line, as an arrow to the next page does: it points the
    /// other way in an app that runs from right to left.
    #[must_use]
    pub const fn directional(mut self) -> Self {
        self.is_directional = true;
        self
    }

    fn key(self, (weight, added): (Weight, i16), is_mirrored: bool) -> IconKey {
        let source = match self.source {
            Source::Svg(svg) => SourceKey::Svg(svg.as_ptr().addr(), svg.len(), added),
            Source::System(name) => SourceKey::System(name, weight),
        };
        IconKey {
            source,
            is_filled: self.is_filled,
            is_mirrored: self.is_directional && is_mirrored,
        }
    }

    fn look(self, weight: Weight, added: i16) -> Look {
        match self.source {
            Source::Svg(svg) => {
                let mut drawing = aratu_svg::parse(svg).unwrap_or_default();
                if added != 0 {
                    let by = 1.0 + f32::from(added) / WEIGHT_OF_A_LINE_AS_THICK;
                    drawing = drawing.thickened(by.max(THINNEST));
                }
                Look::Drawing(if self.is_filled {
                    drawing.filled()
                } else {
                    drawing
                })
            }
            Source::System(name) => {
                let end = if self.is_filled { ".fill" } else { "" };
                Look::System(format!("{name}{end}"), weight)
            }
        }
    }
}

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        let written = (Weight::REGULAR, 0);
        self.key(written, true) == other.key(written, true)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct IconKey {
    source: SourceKey,
    is_filled: bool,
    is_mirrored: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SourceKey {
    Svg(usize, usize, i16),
    System(&'static str, Weight),
}

enum Look {
    Drawing(Drawing),
    System(String, Weight),
}

#[derive(Default)]
pub(crate) struct Icons {
    known: FxHashMap<IconKey, u16>,
    looks: Vec<(Look, bool)>,
}

impl Icons {
    pub(crate) fn index_of(
        &mut self,
        icon: Icon,
        (weight, added): (Weight, i16),
        is_mirrored: bool,
    ) -> u16 {
        let key = icon.key((weight, added), is_mirrored);
        if let Some(index) = self.known.get(&key) {
            return *index;
        }
        let index = u16::try_from(self.looks.len()).expect("fewer than 65,536 icons");
        self.looks.push((icon.look(weight, added), key.is_mirrored));
        self.known.insert(key, index);
        index
    }

    pub(crate) fn cover<'a>(
        &self,
        number: u16,
        size: f32,
        rasterizer: &'a mut Rasterizer,
        (draw, coverage): (Option<DrawSymbol>, &'a mut Vec<u8>),
    ) -> Option<Mask<'a>> {
        let (look, is_mirrored) = &self.looks[usize::from(number)];
        match look {
            Look::Drawing(drawing) => {
                let mask = drawing.cover([0.0, -size], [size; 2], Atlas::LARGEST, rasterizer)?;
                if !is_mirrored {
                    return Some(mask);
                }
                coverage.clear();
                coverage.extend_from_slice(mask.texels);
                turn_around(coverage, mask.width);
                Some(Mask {
                    left: size.ceil() as i32 - mask.left - mask.width as i32,
                    texels: coverage,
                    ..mask
                })
            }
            Look::System(name, weight) => {
                let side = size.ceil();
                let room = [side as u32; 2];
                *coverage = draw?(name, weight.0, size, &mut |icon| (room, inside(size, icon)))?;
                if *is_mirrored {
                    turn_around(coverage, room[0]);
                }
                Some(Mask {
                    left: 0,
                    top: -(side as i32),
                    width: room[0],
                    height: room[1],
                    texels: coverage,
                })
            }
        }
    }
}

fn turn_around(texels: &mut [u8], width: u32) {
    let rows = texels.chunks_exact_mut(width.max(1) as usize);
    rows.for_each(<[u8]>::reverse);
}

// The corners of an icon as large as it fits in a square, in the middle of it.
fn inside(side: f32, icon: [f32; 2]) -> [[f32; 2]; 2] {
    let by = side / icon[0].max(icon[1]);
    let start = icon.map(|length| (side - length * by) / 2.0);
    [start, start.map(|start| side - start)]
}
