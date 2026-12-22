//! What the crate promises, by subject.

mod carets;
mod cut;
mod edits;
mod families;
mod fonts;
mod glyphs;
mod icons;
mod spans;
mod style;
mod ways;
mod wrap;

use aratu_fonts::Platform;
use aratu_scene::{GlyphStyle, Rect, Rgba, Scene};

use crate::{Align, Ink, Paragraph, TextStyle, TextSystem, Weight};

fn mask(ink: Ink) -> GlyphStyle {
    match ink {
        Ink::Mask(glyph) => glyph,
        Ink::Color(_) => panic!("a color glyph"),
    }
}

const STYLE: TextStyle = TextStyle {
    family: None,
    size: 16.0,
    line_height: 20.0,
    color: Rgba::BLACK,
    weight: Weight::REGULAR,
    italic: false,
    align: Align::Start,
    max_lines: None,
    letter_spacing: 0.0,
    tabular: false,
};

fn inks(system: &mut TextSystem, paragraph: &Paragraph, scene: &mut Scene) -> Vec<(Rect, Ink)> {
    inks_at(2.0, system, paragraph, scene)
}

fn inks_at(
    scale: f32,
    system: &mut TextSystem,
    paragraph: &Paragraph,
    scene: &mut Scene,
) -> Vec<(Rect, Ink)> {
    let mut out = Vec::new();
    system.emit(paragraph, 0..paragraph.rows(), scale, scene, &mut out);
    out.iter().map(|glyph| (glyph.rect, glyph.ink)).collect()
}

fn emitted(
    system: &mut TextSystem,
    paragraph: &Paragraph,
    scene: &mut Scene,
) -> Vec<(Rect, GlyphStyle)> {
    let inks = inks(system, paragraph, scene).into_iter();
    inks.map(|(rect, ink)| (rect, mask(ink))).collect()
}

fn glyphs(system: &mut TextSystem, scene: &mut Scene, text: &str) -> Vec<(Rect, GlyphStyle)> {
    let paragraph = system.paragraph(text, STYLE);
    emitted(system, &paragraph, scene)
}

fn first_glyph_x(system: &mut TextSystem, paragraph: &Paragraph) -> f32 {
    emitted(system, paragraph, &mut Scene::new())
        .first()
        .expect("a visible glyph")
        .0
        .x
}

/// A text system that looks in every font of the system for what the interface font lacks.
fn with_every_font() -> TextSystem {
    TextSystem::new().with_platform(Platform {
        installed_fonts: Some(aratu_fonts::installed),
        ..Platform::default()
    })
}

/// A text system that reads the pictures of color glyphs.
#[cfg(target_vendor = "apple")]
fn with_pictures() -> TextSystem {
    with_every_font().with_picture_decoder(|png, [width, height]| {
        let size = aratu_image::Size::Covering(width, height);
        aratu_image::decode(png, size, None).ok()
    })
}

fn sized(size: f32, weight: Weight) -> TextStyle {
    TextStyle {
        weight,
        ..TextStyle::new(size, Rgba::BLACK)
    }
}
