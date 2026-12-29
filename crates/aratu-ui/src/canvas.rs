//! Elements that the app draws: charts, rings, signatures.

mod images;
mod kept;
mod outlined;
mod path;
mod text_style;
mod texts;

use std::cell::Cell;
use std::sync::Arc;

use aratu_image::Fit;
use aratu_reactive::{owner, signal, untrack};
use aratu_scene::{Gradient, Image, Rect, Rgba};
use aratu_vector::{
    Affine, Color, ColorStops, Drawing, Group, Item, Painted, Rasterizer, Shader, Shape, Spread,
    Stencil, StencilKind,
};

use crate::display_scale;
use crate::element::Element;
use crate::element::media::{ImageSource, made_image};
use crate::element::words::Words;
use kept::{Density, Kept, Target};

pub use aratu_vector::{Cap, Join, Stroke};
#[doc(hidden)]
pub use outlined::OutlinedTexts;
pub use path::Path;
pub use text_style::TextStyle;

// The gray that Android weighs the letters of a gradient for.
const GRAY_OF_A_GRADIENT: Rgba = Rgba::rgb(0x7f, 0x80, 0x7f);
const PIXEL_TOLERANCE: f32 = 0.01;

/// What a path or a text is painted with. A gradient goes over the box around it.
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
    target: Target,
    kept: Option<Box<Kept>>,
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

    /// Writes a text or a number at a point, in a size such as `12.0` or in a `TextStyle`. It grows
    /// with the text size of the user, so take the room for it from `measure_text`, not a number.
    pub fn text(
        &mut self,
        text: impl Words,
        at: [f32; 2],
        style: impl Into<TextStyle>,
        paint: impl Into<Paint>,
    ) {
        let (style, paint) = (style.into(), paint.into());
        if at.iter().all(|side| side.is_finite()) {
            text.read(|text| self.write(text, at, &style, paint));
        }
    }

    /// Returns the width and the height that a text takes in the text size of the user, before it
    /// is drawn: the room for it beside a chart, or whether it would touch the label before it.
    pub fn measure_text(&mut self, text: impl Words, style: impl Into<TextStyle>) -> [f32; 2] {
        let style = style.into();
        text.read(|text| self.with_kept(|_, kept| kept.size_of(text, &style)))
    }

    /// Draws an image into a rectangle, stretched to fill it. It is resized once for each size,
    /// which takes a while for a large photo: decode one to about the size that it shows at.
    pub fn image(&mut self, image: &Image, to: Rect) {
        self.image_part(image, [0, 0, image.width(), image.height()], to);
    }

    /// Draws a part of an image, `[x, y, width, height]` in its pixels, into a rectangle.
    pub fn image_part(&mut self, image: &Image, part: [u32; 4], to: Rect) {
        self.with_kept(|canvas, kept| canvas.items.extend(kept.image(image, part, to)));
    }

    /// Shows only inside of a path what `draw` draws.
    pub fn clip(&mut self, path: &Path, draw: impl FnOnce(&mut Self)) {
        let inside = shape(path, None, aratu_vector::Paint::Ink, 1.0);
        let group = Group::new(self.drawn_apart(draw));
        let whole_pixels = inside.as_box().filter(|area| self.is_on_pixels(area));
        self.items.push(Item::Group(match whole_pixels {
            Some(area) => Group {
                area: Some(area),
                ..group
            },
            None => Group {
                stencils: vec![Stencil {
                    items: vec![Item::Shape(inside)],
                    kind: StencilKind::Alpha,
                    is_inverted: false,
                }],
                ..group
            },
        }));
    }

    /// Fades what `draw` draws as one picture, so that nothing shows through its parts.
    pub fn fade(&mut self, opacity: f32, draw: impl FnOnce(&mut Self)) {
        let group = Group::new(self.drawn_apart(draw));
        self.items.push(Item::Group(Group {
            opacity: opacity.clamp(0.0, 1.0),
            ..group
        }));
    }

    fn is_on_pixels(&self, area: &[[f32; 2]; 2]) -> bool {
        let scale = match self.target {
            Target::Element { .. } => untrack(display_scale),
            Target::Image { scale } => scale,
        };
        let mut sides = area.as_flattened().iter().map(|side| side * scale);
        sides.all(|side| (side - side.round()).abs() < PIXEL_TOLERANCE)
    }

    fn drawn_apart(&mut self, draw: impl FnOnce(&mut Self)) -> Vec<Item> {
        let outer = std::mem::take(&mut self.items);
        draw(self);
        std::mem::replace(&mut self.items, outer)
    }

    fn add(&mut self, path: &Path, stroke: Option<Stroke>, paint: Paint) {
        let (paint, opacity) = self.paint_over(|| path.bounds(), paint);
        self.items
            .push(Item::Shape(shape(path, stroke, paint, opacity)));
    }

    fn write(&mut self, text: &str, at: [f32; 2], style: &TextStyle, paint: Paint) {
        let ink = match paint {
            Paint::Color(color) => color,
            Paint::Gradient(_) => GRAY_OF_A_GRADIENT,
        };
        self.with_kept(|canvas, kept| {
            if let Some(letters) = kept.letters((text, style, ink), at) {
                let paint = canvas.paint_over(|| letters.rect_in_points, paint);
                canvas.items.extend(letters.painted_with(paint));
            }
        });
    }

    fn with_kept<R>(&mut self, f: impl FnOnce(&mut Self, &mut Kept) -> R) -> R {
        let make = || Box::new(Kept::new(self.target, self.size));
        let mut kept = self.kept.take().unwrap_or_else(make);
        let result = f(self, &mut kept);
        self.kept = Some(kept);
        result
    }

    fn paint_over(
        &mut self,
        area: impl FnOnce() -> Rect,
        paint: Paint,
    ) -> (aratu_vector::Paint, f32) {
        match paint {
            Paint::Color(color) => solid(color),
            Paint::Gradient(gradient) => self.gradient_over(area(), &gradient),
        }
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
    pub(crate) density: Option<Density>,
    pub(crate) reach: Option<[f32; 2]>,
    pub(crate) painter: Painter,
}

// It comes with what was drawn, so that an app without a canvas does not have it (ADR-0154).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Painter {
    pub(crate) paint: fn(&Drawing, f32, &mut Rasterizer) -> Option<Painted>,
    pub(crate) repaint: fn(Painted, &Drawing, &Drawing, &mut Rasterizer) -> Option<Painted>,
}

const PAINTER: Painter = Painter {
    paint: Painted::new,
    repaint: Painted::update,
};

impl PartialEq for Sketch {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Sketch {}

impl Sketch {
    pub(crate) fn of_image(size: [f32; 2], scale: f32, draw: impl FnOnce(&mut Canvas)) -> Self {
        Self::new(size, Target::Image { scale }, &Cell::default(), draw)
    }

    fn new(
        size: [f32; 2],
        target: Target,
        kept: &Cell<Option<Box<Kept>>>,
        draw: impl FnOnce(&mut Canvas),
    ) -> Self {
        let mut canvas = Canvas {
            size,
            items: Vec::new(),
            gradients: Vec::new(),
            target,
            kept: kept.take(),
        };
        if let Some(kept) = &mut canvas.kept {
            kept.begin(size);
        }
        if size.iter().all(|side| *side > 0.0) {
            draw(&mut canvas);
        }
        let density = canvas.kept.as_mut().and_then(|kept| kept.end());
        kept.set(canvas.kept);
        Self {
            id: next_id(),
            drawing: Arc::new(Drawing {
                origin: [0.0; 2],
                size,
                items: canvas.items,
                gradients: canvas.gradients,
            }),
            density,
            reach: None,
            painter: PAINTER,
        }
    }

    /// What a crate of the framework drew by itself, in the points of its element. `reach` is the size of
    /// what is painted in it, which may be a small part.
    #[doc(hidden)]
    pub fn drawn(drawing: Drawing, reach: [f32; 2]) -> Self {
        Self {
            id: next_id(),
            drawing: Arc::new(drawing),
            density: None,
            reach: Some(reach),
            painter: PAINTER,
        }
    }
}

fn next_id() -> u64 {
    thread_local! {
        static LAST: Cell<u64> = const { Cell::new(0) };
    }
    LAST.set(LAST.get() + 1);
    LAST.get()
}

/// Returns the width and the height that a text takes on a canvas, where it is laid out before it is drawn,
/// as in a `memo` that several read. Reactive: it follows the text size of the user.
pub fn measure_text(text: impl Words, style: impl Into<TextStyle>) -> [f32; 2] {
    let style = style.into();
    text.read(|text| kept::size_of(text, &style))
}

/// An element that the app draws, and draws again when its size or a signal that `draw` read
/// changes. A screen reader says the texts on it, or its `accessibility_label` if it has one.
#[track_caller]
pub fn canvas(draw: impl Fn(&mut Canvas) + 'static) -> Element {
    let size = signal([0.0; 2]);
    let (target, kept) = (Target::Element { scope: owner() }, Cell::default());
    let source = move || ImageSource::Drawing(Sketch::new(size.get(), target, &kept, &draw));
    let drawn = made_image(source).fit(Fit::Fill).measure(size);
    drawn.left_to_right()
}
