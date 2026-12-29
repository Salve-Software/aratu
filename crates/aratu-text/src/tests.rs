mod carets;
mod cut;
mod damaged;
mod drawn;
mod edits;
mod families;
mod fonts;
mod glyphs;
mod icons;
mod justified;
mod optimal;
#[cfg(target_os = "macos")]
mod rows;
mod spans;
mod style;
mod styled_lines;
mod timings;
mod tones;
mod ways;
mod whole_pixels;
mod wrap;

use aratu_fonts::Platform;
use aratu_scene::{GlyphStyle, Rect, Rgba, Scene};

use crate::{Align, Ink, LineBreaks, Paragraph, TextStyle, TextSystem, Weight};

fn mask(ink: Ink) -> GlyphStyle {
    match ink {
        Ink::Mask(glyph) => glyph,
        Ink::Color(_) => panic!("a color glyph"),
    }
}

const STYLE: TextStyle = TextStyle {
    family: None,
    size: 16.0,
    line_height: Some(20.0),
    color: Rgba::BLACK,
    weight: Weight::REGULAR,
    italic: false,
    align: Align::Start,
    line_align: Align::Center,
    vertical_align: Align::Start,
    snaps_to_last_line: false,
    snaps_letters: false,
    line_breaks: LineBreaks::Greedy,
    justifies: false,
    max_lines: None,
    has_ellipsis: true,
    letter_spacing: 0.0,
    tabular: false,
};

const SNAPPED: TextStyle = TextStyle {
    snaps_letters: true,
    ..STYLE
};

const AS_TEXT_VIEW: TextStyle = TextStyle {
    line_breaks: LineBreaks::Optimal,
    ..SNAPPED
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

fn with_every_font() -> TextSystem {
    TextSystem::new().with_platform(Platform {
        installed_fonts: Some(aratu_fonts::installed),
        ..Platform::default()
    })
}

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
