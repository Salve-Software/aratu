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
fn a_filled_icon_has_what_its_lines_close() {
    const BOXES: Icon = Icon::new(
        "<svg viewBox='0 0 20 20' fill='none' stroke='#000' stroke-width='2'>
         <path d='M1 1H9V9H1Z'/><g opacity='0.9'><path d='M11 1H19V9H11Z'/></g>
         <path d='M1 19H19V13'/></svg>",
    );
    const MIDDLES: [[u32; 2]; 3] = [[10, 10], [30, 10], [10, 30]];
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut covered = |shown: Icon| {
        let paragraph = icon(&mut system, shown, 20.0);
        let [x, y, ..] = emitted(&mut system, &paragraph, &mut scene)[0].1.atlas;
        let corner = [x, y].map(u32::from);
        let texels = scene.atlas.texels();
        MIDDLES.map(|[right, down]| texels.row([corner[0] + right, corner[1] + down], 1)[0] > 0)
    };
    assert_eq!(covered(BOXES), [false; 3]);
    assert_eq!(covered(BOXES.filled()), [true, true, false]);
    assert_eq!(covered(BOXES), [false; 3], "it stays as it was");
    assert_ne!(BOXES, BOXES.filled());
}

#[test]
fn an_icon_that_points_somewhere_is_turned_around_in_what_is_mirrored() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut left_is_covered = |shown: Icon, is_mirrored: bool| {
        let mut paragraph = icon(&mut system, shown, 20.0);
        system.mirror(&mut paragraph, is_mirrored);
        let (rect, style) = emitted(&mut system, &paragraph, &mut scene)[0];
        let [x, y, ..] = style.atlas.map(u32::from);
        let row = scene.atlas.texels().row([x, y], (2.0 * rect.w) as u32);
        [
            rect.x == 0.0 && row[0] == 255,
            rect.x + rect.w == 20.0 && row[row.len() - 1] == 255,
        ]
    };
    assert_eq!(left_is_covered(HALF, true), [true, false], "a clock stays");
    assert_eq!(left_is_covered(HALF.directional(), false), [true, false]);
    assert_eq!(left_is_covered(HALF.directional(), true), [false, true]);
    assert_ne!(HALF, HALF.directional());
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

#[test]
fn an_icon_gets_heavier_with_the_text_that_the_user_makes_heavier() {
    const LINE: Icon = Icon::new(
        "<svg viewBox='0 0 20 20'><path d='M0 10h20' stroke='#000' stroke-width='5'/></svg>",
    );
    const BAR: Icon = Icon::new("<svg viewBox='0 0 20 20'><path d='M0 5h20v5h-20z'/></svg>");
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut heights = |added| {
        system.set_added_weight(added);
        [LINE, BAR].map(|shown| {
            let paragraph = icon(&mut system, shown, 20.0);
            emitted(&mut system, &paragraph, &mut scene)[0].0.h
        })
    };
    assert_eq!(heights(0), [5.0, 5.0]);
    assert_eq!(heights(200), [7.0, 5.0], "a line, and not what is filled");
    assert_eq!(heights(300), [8.0, 5.0]);
    assert_eq!(heights(0), [5.0, 5.0]);

    let mut system = TextSystem::new().with_platform(Platform {
        draw_symbol: Some(draw_house),
        ..Platform::default()
    });
    let mut shade = |added, weight| {
        system.set_added_weight(added);
        let mut paragraph = Paragraph::new(STYLE);
        let style = TextStyle { weight, ..STYLE };
        system.set_icon(&mut paragraph, Icon::system("house"), style);
        let [x, y, ..] = emitted(&mut system, &paragraph, &mut scene)[0].1.atlas;
        scene.atlas.texels().row([x, y].map(u32::from), 1)[0]
    };
    let bold = shade(0, Weight::BOLD);
    assert_eq!(shade(300, Weight::REGULAR), bold);
    assert_ne!(shade(0, Weight::REGULAR), bold);
}

#[test]
fn a_filled_icon_of_the_system_has_its_name() {
    let draw: aratu_fonts::DrawSymbol = |name, weight, size, place| {
        let name = name.strip_suffix(".fill")?;
        draw_house(name, weight, size, place)
    };
    let mut system = TextSystem::new().with_platform(Platform {
        draw_symbol: Some(draw),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let house = Icon::system("house");
    for (shown, count) in [(house, 0), (house.filled(), 1)] {
        let paragraph = icon(&mut system, shown, 16.0);
        assert_eq!(emitted(&mut system, &paragraph, &mut scene).len(), count);
    }
}
