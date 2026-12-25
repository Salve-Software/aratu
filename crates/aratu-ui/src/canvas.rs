//! Elements that the app draws: charts, rings, signatures.

mod path;

use std::cell::Cell;
use std::sync::Arc;

use aratu_image::Fit;
use aratu_reactive::signal;
use aratu_scene::{Rect, Rgba};
use aratu_vector::{
    Affine, Color, ColorStops, Drawing, Group, Item, Shader, Shape, Spread, Stencil, StencilKind,
};

use crate::element::Element;
use crate::element::decoration::Gradient;
use crate::element::media::{ImageSource, image};

pub use aratu_vector::{Cap, Join, Stroke};
pub use path::Path;

/// What a path is painted with. A gradient goes over the box around the path.
#[derive(Clone, Copy, Debug, PartialEq)]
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
            Paint::Gradient(gradient) => match shader_over(path.bounds(), gradient) {
                Some(shader) => {
                    let Ok(index) = u16::try_from(self.gradients.len()) else {
                        return;
                    };
                    self.gradients.push(aratu_vector::Gradient {
                        shader,
                        map: Affine::default(),
                        of_box: false,
                    });
                    (aratu_vector::Paint::Gradient(index), 1.0)
                }
                None => solid(gradient.from),
            },
        };
        self.items
            .push(Item::Shape(shape(path, stroke, paint, opacity)));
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

fn shader_over(rect: Rect, gradient: Gradient) -> Option<Shader> {
    let (across, up) = gradient.radians.sin_cos();
    let length = (rect.w * across).abs() + (rect.h * up).abs();
    let center = [rect.x + rect.w / 2.0, rect.y + rect.h / 2.0];
    let end = |part: f32| {
        let by = length * part;
        [center[0] + across * by, center[1] - up * by]
    };
    let stops = vec![
        (0.0, premultiplied(gradient.from)),
        (1.0, premultiplied(gradient.to)),
    ];
    let line = ColorStops {
        stops,
        spread: Spread::Pad,
    };
    Shader::linear(end(-0.5), end(0.5), line)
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
    fn new(size: [f32; 2], draw: impl FnOnce(&mut Canvas)) -> Self {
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
