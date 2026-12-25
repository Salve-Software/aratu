use aratu_fonts::{PlaceSymbol, Platform};
use aratu_scene::{Rect, Scene};

use super::{STYLE, emitted};
use crate::{Icon, Paragraph, TextStyle, TextSystem, Weight};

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
    let half = icon(&mut system, HALF, 20.0);
    assert_eq!(half.extent(), (20.0, 20.0));
    assert_eq!((half.min_width(), half.rows()), (20.0, 1));
    assert_eq!(half.baseline(), 20.0);

    let [(rect, style)] = emitted(&mut system, &half, &mut scene)[..] else {
        panic!("one glyph");
    };
    assert_eq!(rect, Rect::new(0.0, 0.0, 20.0, 20.0));
    let [x, y, width, _] = style.atlas.map(u32::from);
    let texel = |right: u32, down: u32| scene.atlas.texels().row([x + right, y + down], 1)[0];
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
    system.restyle(&mut paragraph, larger);
    assert_eq!(
        (paragraph.icon(), paragraph.extent()),
        (Some(HALF), (30.0, 30.0))
    );

    system.reset(&mut paragraph, "words", STYLE);
    assert_eq!(paragraph.icon(), None);
    assert_eq!(paragraph.extent(), system.measure("words", STYLE, None));
    system.restyle(&mut paragraph, larger);
    assert_eq!(paragraph.extent(), system.measure("words", larger, None));
}

#[test]
fn an_icon_that_is_no_svg_shows_nothing() {
    let mut system = TextSystem::new();
    let none = icon(&mut system, Icon::new("a word"), 20.0);
    assert_eq!(none.extent(), (20.0, 20.0));
    assert!(emitted(&mut system, &none, &mut Scene::new()).is_empty());
}

fn draw_house(name: &str, weight: u16, size: f32, place: PlaceSymbol<'_>) -> Option<Vec<u8>> {
    let shade = u8::try_from(weight / 4).expect("a weight");
    (name == "house").then(|| {
        let ([width, height], ends) = place([size, 2.0 * size]);
        assert_eq!(
            ends,
            [[size / 4.0, 0.0], [size * 0.75, size]],
            "whole, in the middle"
        );
        vec![shade; (width * height) as usize]
    })
}

#[test]
fn an_icon_of_the_system_is_as_heavy_as_its_text() {
    let mut system = TextSystem::new().with_platform(Platform {
        draw_symbol: Some(draw_house),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let mut drawn = |name: &str, weight| {
        let icon = Icon::system(name.to_owned().leak());
        let mut paragraph = Paragraph::new(STYLE);
        let style = TextStyle { weight, ..STYLE };
        system.set_icon(&mut paragraph, icon, style);
        assert_eq!(paragraph.extent(), (16.0, 16.0));
        emitted(&mut system, &paragraph, &mut scene)
    };
    let regular = drawn("house", Weight::REGULAR);
    let bold = drawn("house", Weight::BOLD);
    assert_eq!(regular[0].0, Rect::new(0.0, 0.0, 16.0, 16.0));
    assert_eq!(bold[0].0, regular[0].0);
    assert_ne!(bold[0].1.atlas, regular[0].1.atlas);
    assert_eq!(drawn("house", Weight::BOLD), bold, "the same name");
    assert_eq!(drawn("no such icon", Weight::BOLD), []);
}
