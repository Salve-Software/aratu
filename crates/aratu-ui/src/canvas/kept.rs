//! What a canvas has in pixels, kept from one time that it is drawn to the next.

use std::fmt;

use aratu_reactive::{Scope, Signal, signal, unowned, untrack};
use aratu_scene::{Image, Rect, Rgba};
use aratu_text::TextSystem;
use aratu_vector::{Item, Paint};

use super::images::Images;
use super::text_style::TextStyle;
use super::texts::{LayoutScales, Spot, Texts, Written};
use crate::display_scale;
use crate::host::environment::{UserLetters, user_letters};
use crate::host::{labels, sketches};

#[derive(Clone, Copy)]
pub(super) enum Target {
    Element { scope: Option<Scope> },
    Image { scale: f32 },
}

// The scale that the bitmaps of a drawing were made for, and where to ask for those of another.
#[derive(Clone, Copy)]
pub(crate) struct Density {
    pub(crate) made_for: f32,
    pub(crate) asked: Signal<f32>,
}

impl fmt::Debug for Density {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Density({})", self.made_for)
    }
}

// An image may be drawn on any thread, where the texts of the screen are not.
pub(super) enum Letters {
    OfScreen,
    OfImage(f32, Option<Box<TextSystem>>),
}

impl Letters {
    pub(super) fn with<R>(&mut self, f: impl FnOnce(&mut TextSystem) -> R) -> R {
        match self {
            Self::OfScreen => labels::with_text_system(f),
            Self::OfImage(scale, system) => {
                let make = || Box::new(labels::text_system_apart(*scale));
                f(system.get_or_insert_with(make))
            }
        }
    }
}

pub(super) struct Kept {
    asked: Option<Signal<f32>>,
    scales: LayoutScales,
    scale: f32,
    view: [i32; 2],
    letters: Letters,
    texts: Texts,
    images: Images,
}

pub(super) fn size_of(text: &str, style: &TextStyle) -> [f32; 2] {
    let scales = LayoutScales {
        letters: user_letters(),
        pixels_per_point: display_scale(),
    };
    Written::laid_out(text, style, scales, &mut Letters::OfScreen).size
}

pub(super) struct Placed<'a> {
    written: &'a Written,
    corner: [i32; 2],
    scale: f32,
    pub(super) rect_in_points: Rect,
}

impl Placed<'_> {
    pub(super) fn painted_with(&self, paint: (Paint, f32)) -> Option<Item> {
        self.written.item(self.corner, self.scale, paint)
    }
}

impl Kept {
    pub(super) fn new(target: Target, size: [f32; 2]) -> Self {
        let (scale, asked, letters) = match target {
            Target::Element { scope } => {
                let scale = sketches::scale_in(size, untrack(display_scale));
                let make = || signal(scale);
                let asked = match scope {
                    Some(scope) => scope.run(make),
                    None => unowned(make),
                };
                (scale, Some(asked), Letters::OfScreen)
            }
            Target::Image { scale } => (scale, None, Letters::OfImage(scale, None)),
        };
        let scales = LayoutScales {
            letters: UserLetters::AS_WRITTEN,
            pixels_per_point: scale,
        };
        let mut kept = Self {
            asked,
            scales,
            scale,
            view: [0; 2],
            letters,
            texts: Texts::default(),
            images: Images::default(),
        };
        kept.begin(size);
        kept
    }

    pub(super) fn begin(&mut self, size: [f32; 2]) {
        if let Some(asked) = self.asked {
            let scales = LayoutScales {
                letters: user_letters(),
                pixels_per_point: display_scale(),
            };
            let scale = asked.get();
            if (scale, scales) != (self.scale, self.scales) {
                (self.scale, self.scales) = (scale, scales);
                self.texts.clear();
                self.images.clear();
            }
        }
        self.view = size.map(|side| (side * self.scale).round() as i32);
    }

    pub(super) fn end(&mut self) -> Option<Density> {
        self.texts.end();
        self.images.end();
        let made_for = self.scale;
        self.asked.map(|asked| Density { made_for, asked })
    }

    pub(super) fn size_of(&mut self, text: &str, style: &TextStyle) -> [f32; 2] {
        let wanted = (text, style, None);
        (self.texts)
            .find(wanted, self.scales, &mut self.letters)
            .size
    }

    pub(super) fn image(&mut self, image: &Image, part: [u32; 4], to: Rect) -> Option<Item> {
        (self.images).item((image, part), to, (self.scale, self.view))
    }

    pub(super) fn letters(
        &mut self,
        (text, style, ink): (&str, &TextStyle, Rgba),
        at: [f32; 2],
    ) -> Option<Placed<'_>> {
        let (scale, view) = (self.scale, self.view);
        let wanted = (text, style, Some(ink));
        let written = (self.texts).find(wanted, self.scales, &mut self.letters);
        let (corner, rect_in_points) = written.place_at(at, scale);
        let spot = Spot { corner, view };
        if !written.is_seen_at(spot, scale) {
            return None;
        }
        written.draw(&mut self.letters, spot, scale, ink);
        Some(Placed {
            written,
            corner,
            scale,
            rect_in_points,
        })
    }
}
