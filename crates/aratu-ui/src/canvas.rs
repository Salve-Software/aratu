//! Elements that the app draws: charts, rings, signatures.

mod path;

use std::cell::Cell;
use std::sync::Arc;

use aratu_image::Fit;
use aratu_reactive::signal;
use aratu_scene::{Gradient, Rect, Rgba};
use aratu_vector::{
    Affine, Color, ColorStops, Drawing, Group, Item, Shader, Shape, Spread, Stencil, StencilKind,
};

use crate::element::Element;
use crate::element::media::{ImageSource, image};

pub use aratu_vector::{Cap, Join, Stroke};
pub use path::Path;

/// What a path is painted with. A gradient goes over the box around the path.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Color(Rgba),
    Gradient(Gradient),
}

impl From<Rgba> for Paint {
    fn from(color: Rgba) -> Self {
        Self::Color(color)
    }
}

impl From<Gradient> for Paint {
    fn from(gradient: Gradient) -> Self {
        Self::Gradient(gradient)
    }
}

/// What the function of a `canvas` draws on, in points from the top left corner. What goes past the
/// edges is cut, and what comes later is above.
pub struct Canvas {
    size: [f32; 2],
    items: Vec<Item>,
    gradients: Vec<aratu_vector::Gradient>,
}

impl Canvas {
    /// The width and the height of the element.
    pub fn size(&self) -> [f32; 2] {
        self.size
    }

    /// Fills the inside of a path.
    pub fn fill(&mut self, path: &Path, paint: impl Into<Paint>) {
        self.add(path, None, paint.into());
    }

    /// Draws a line along a path.
    pub fn stroke(&mut self, path: &Path, stroke: Stroke, paint: impl Into<Paint>) {
        self.add(path, Some(stroke), paint.into());
    }

    /// Shows only inside of a path what `draw` draws.
    pub fn clip(&mut self, path: &Path, draw: impl FnOnce(&mut Self)) {
        let inside = Item::Shape(shape(path, None, aratu_vector::Paint::Ink, 1.0));
        let stencil = Stencil {
            items: vec![inside],
            kind: StencilKind::Alpha,
        };
        self.group(vec![stencil], 1.0, draw);
    }

    /// Fades what `draw` draws as one picture, so that nothing shows through its parts.
    pub fn fade(&mut self, opacity: f32, draw: impl FnOnce(&mut Self)) {
        self.group(Vec::new(), opacity.clamp(0.0, 1.0), draw);
    }

    fn group(&mut self, stencils: Vec<Stencil>, opacity: f32, draw: impl FnOnce(&mut Self)) {
        let outer = std::mem::take(&mut self.items);
        draw(self);
        let items = std::mem::replace(&mut self.items, outer);
        self.items.push(Item::Group(Group {
            items,
            area: None,
            stencils,
            opacity,
        }));
    }

    fn add(&mut self, path: &Path, stroke: Option<Stroke>, paint: Paint) {
        let (paint, opacity) = match paint {
            Paint::Color(color) => solid(color),
            Paint::Gradient(gradient) => self.gradient_over(path.bounds(), &gradient),
        };
        self.items
            .push(Item::Shape(shape(path, stroke, paint, opacity)));
    }

    fn gradient_over(&mut self, rect: Rect, gradient: &Gradient) -> (aratu_vector::Paint, f32) {
        let index = u16::try_from(self.gradients.len()).ok();
        let Some((shader, index)) = shader_over(rect, gradient).zip(index) else {
            let last = gradient.stops().last();
            return solid(last.map_or(Rgba::TRANSPARENT, |(_, color)| color));
        };
        self.gradients.push(aratu_vector::Gradient {
            shader,
            map: Affine::default(),
            of_box: false,
        });
        (aratu_vector::Paint::Gradient(index), 1.0)
    }
}

fn solid(color: Rgba) -> (aratu_vector::Paint, f32) {
    let [red, green, blue, alpha] = color.0;
    let paint = aratu_vector::Paint::Color([red, green, blue]);
    (paint, f32::from(alpha) / 255.0)
}

fn shape(path: &Path, stroke: Option<Stroke>, paint: aratu_vector::Paint, opacity: f32) -> Shape {
    Shape {
        steps: path.steps.clone(),
        map: Affine::default(),
        stroke,
        even_odd: false,
        paint,
        opacity,
    }
}

fn shader_over(Rect { x, y, w, h }: Rect, gradient: &Gradient) -> Option<Shader> {
    let along = gradient.along([w, h]);
    let in_a_point = |change: f32, side: f32| if side > 0.0 { change / side } else { 0.0 };
    let slope = [in_a_point(along.across, w), in_a_point(along.down, h)];
    let square = slope[0] * slope[0] + slope[1] * slope[1];
    let way = slope.map(|side| side / square);
    let at = |place: f32| {
        let by = place - along.corner;
        [x + way[0] * by, y + way[1] * by]
    };
    let stops = gradient.stops();
    let line = ColorStops {
        stops: stops
            .map(|(at, color)| (at, premultiplied(color)))
            .collect(),
        spread: Spread::Pad,
    };
    Shader::linear(at(0.0), at(1.0), line)
}

fn premultiplied(color: Rgba) -> Color {
    let [red, green, blue, alpha] = color.0.map(|channel| f32::from(channel) / 255.0);
    [red * alpha, green * alpha, blue * alpha, alpha]
}

/// What was drawn on a canvas.
#[derive(Clone, Debug)]
pub struct Sketch {
    pub(crate) id: u64,
    pub(crate) drawing: Arc<Drawing>,
}

impl PartialEq for Sketch {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Sketch {}

impl Sketch {
    pub(crate) fn new(size: [f32; 2], draw: impl FnOnce(&mut Canvas)) -> Self {
        thread_local! {
            static LAST: Cell<u64> = const { Cell::new(0) };
        }
        let mut canvas = Canvas {
            size,
            items: Vec::new(),
            gradients: Vec::new(),
        };
        if size.iter().all(|side| *side > 0.0) {
            draw(&mut canvas);
        }
        let id = LAST.get() + 1;
        LAST.set(id);
        Self {
            id,
            drawing: Arc::new(Drawing {
                origin: [0.0; 2],
                size,
                items: canvas.items,
                gradients: canvas.gradients,
            }),
        }
    }
}

/// An element that the app draws, and draws again when its size or a signal that `draw` read
/// changes.
#[track_caller]
pub fn canvas(draw: impl Fn(&mut Canvas) + 'static) -> Element {
    let size = signal([0.0; 2]);
    let source = move || ImageSource::Drawing(Sketch::new(size.get(), &draw));
    image(source).fit(Fit::Fill).measure(size)
}
