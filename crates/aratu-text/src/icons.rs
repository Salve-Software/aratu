//! Icons, handled as the glyphs of a made-up font.

use aratu_fonts::DrawSymbol;
use aratu_scene::Atlas;
use aratu_vector::{Drawing, Mask, Rasterizer};
use rustc_hash::FxHashMap;

use crate::Weight;

/// An icon, drawn at the size and in the color of the text around it.
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    source: Source,
    is_filled: bool,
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
            is_filled: false,
        }
    }

    /// The same icon with what its lines close filled, as a star that was given. One of the system
    /// is its variant that ends in `.fill`.
    #[must_use]
    pub const fn filled(mut self) -> Self {
        self.is_filled = true;
        self
    }

    fn key(self, weight: Weight) -> IconKey {
        let source = match self.source {
            Source::Svg(svg) => SourceKey::Svg(svg.as_ptr().addr(), svg.len()),
            Source::System(name) => SourceKey::System(name, weight),
        };
        IconKey(source, self.is_filled)
    }

    fn look(self, weight: Weight) -> Look {
        match self.source {
            Source::Svg(svg) => {
                let drawing = aratu_svg::parse(svg).unwrap_or_default();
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
        self.key(Weight::REGULAR) == other.key(Weight::REGULAR)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct IconKey(SourceKey, bool);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SourceKey {
    Svg(usize, usize),
    System(&'static str, Weight),
}

enum Look {
    Drawing(Drawing),
    System(String, Weight),
}

#[derive(Default)]
pub(crate) struct Icons {
    known: FxHashMap<IconKey, u16>,
    looks: Vec<Look>,
}

impl Icons {
    pub(crate) fn index_of(&mut self, icon: Icon, weight: Weight) -> u16 {
        *self.known.entry(icon.key(weight)).or_insert_with(|| {
            self.looks.push(icon.look(weight));
            u16::try_from(self.looks.len() - 1).expect("fewer than 65,536 icons")
        })
    }

    pub(crate) fn cover<'a>(
        &self,
        number: u16,
        size: f32,
        rasterizer: &'a mut Rasterizer,
        (draw, coverage): (Option<DrawSymbol>, &'a mut Vec<u8>),
    ) -> Option<Mask<'a>> {
        match &self.looks[usize::from(number)] {
            Look::Drawing(drawing) => {
                drawing.cover([0.0, -size], [size; 2], Atlas::LARGEST, rasterizer)
            }
            Look::System(name, weight) => {
                let side = size.ceil();
                let room = [side as u32; 2];
                *coverage = draw?(name, weight.0, size, &mut |icon| (room, inside(size, icon)))?;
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

// The corners of an icon as large as it fits in a square, in the middle of it.
fn inside(side: f32, icon: [f32; 2]) -> [[f32; 2]; 2] {
    let by = side / icon[0].max(icon[1]);
    let start = icon.map(|length| (side - length * by) / 2.0);
    [start, start.map(|start| side - start)]
}
