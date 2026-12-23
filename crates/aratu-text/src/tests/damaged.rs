use aratu_damage::read_damaged;
use aratu_scene::Scene;

use super::{STYLE, inks};
use crate::{FontFamily, TextStyle, TextSystem};

const LAYERS: &[u8] = include_bytes!("../../tests/fixtures/layers.ttf");

fn draw_with(font: &[u8]) {
    let font: &'static [u8] = Box::leak(font.to_vec().into_boxed_slice());
    let files: &'static [&'static [u8]] = Box::leak(Box::new([font]));
    let family = Box::leak(Box::new(FontFamily::new(files)));
    let mut system = TextSystem::new();
    let style = TextStyle {
        family: Some(family),
        ..STYLE
    };
    let mut paragraph = system.paragraph("ABCDEFGHIJ abcdefghij 0123", style);
    system.set_width(&mut paragraph, Some(60.0));
    inks(&mut system, &paragraph, &mut Scene::new());
}

#[test]
fn a_damaged_font_draws_something_or_nothing() {
    draw_with(LAYERS);
    read_damaged(LAYERS, draw_with);
}
