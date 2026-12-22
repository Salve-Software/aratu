//! Icons, which are glyphs.

use aratu_scene::{Rect, Scene};

use super::{STYLE, emitted};
use crate::{Icon, Paragraph, TextStyle, TextSystem};

/// The left half of its box and a line across the middle, a tenth of the box wide.
const HALF: Icon = Icon::new(
    "<svg viewBox='0 0 20 20'><path d='M0 0h10v20H0z'/><path d='M0 10h20' stroke='red'
     stroke-width='2'/></svg>",
);

fn icon(system: &mut TextSystem, icon: Icon, size: f32) -> Paragraph {
    let style = TextStyle { size, ..STYLE };
    let mut paragraph = Paragraph::new(style);
    system.set_icon(&mut paragraph, icon, style);
    paragraph
}

#[test]
fn an_icon_is_a_glyph_as_large_as_its_text() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut half = icon(&mut system, HALF, 20.0);
    assert_eq!(half.extent(), (20.0, 20.0));
    assert_eq!((half.min_width(), half.rows()), (20.0, 1));
    assert_eq!(system.baseline_in(&mut half, None), 20.0);

    let [(rect, style)] = emitted(&mut system, &half, &mut scene)[..] else {
        panic!("one glyph");
    };
    assert_eq!(rect, Rect::new(0.0, 0.0, 20.0, 20.0));
    let [x, y, width, _] = style.atlas.map(usize::from);
    let across = scene.atlas.size().0 as usize;
    let texel = |right: usize, down: usize| scene.atlas.pixels()[(y + down) * across + x + right];
    assert_eq!(width, 40);
    assert_eq!([texel(19, 0), texel(20, 0)], [255, 0], "the half");
    assert_eq!(
        [17, 18, 21, 22].map(|down| texel(39, down)),
        [0, 255, 255, 0]
    );

    let again = emitted(&mut system, &half, &mut scene);
    assert_eq!(again[0].1.atlas, style.atlas, "it is drawn once");
    let larger = icon(&mut system, HALF, 24.0);
    assert_ne!(
        emitted(&mut system, &larger, &mut scene)[0].1.atlas,
        style.atlas
    );
}

#[test]
fn a_paragraph_keeps_its_icon_in_another_style_until_it_has_a_text() {
    let mut system = TextSystem::new();
    let mut paragraph = icon(&mut system, HALF, 20.0);
    let larger = TextStyle {
        size: 30.0,
        ..STYLE
    };
    system.restyle(&mut paragraph, "", larger);
    assert_eq!(
        (paragraph.icon(), paragraph.extent()),
        (Some(HALF), (30.0, 30.0))
    );

    system.reset(&mut paragraph, "words", STYLE);
    assert_eq!(paragraph.icon(), None);
    assert_eq!(paragraph.extent(), system.measure("words", STYLE, None));
    system.restyle(&mut paragraph, "words", larger);
    assert_eq!(paragraph.extent(), system.measure("words", larger, None));
}

#[test]
fn an_icon_that_is_no_svg_shows_nothing() {
    let mut system = TextSystem::new();
    let none = icon(&mut system, Icon::new("a word"), 20.0);
    assert_eq!(none.extent(), (20.0, 20.0));
    assert!(emitted(&mut system, &none, &mut Scene::new()).is_empty());
}
