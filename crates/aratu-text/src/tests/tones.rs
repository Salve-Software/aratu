use aratu_fonts::Platform;
use aratu_scene::{Rgba, Scene};

use super::{STYLE, emitted};
use crate::{Icon, Paragraph, Span, TextStyle, TextSystem};

const DOT: Icon = Icon::new("<svg viewBox='0 0 9 9'><circle cx='4' cy='4' r='3'/></svg>");
const IN_WHITE: TextStyle = TextStyle {
    color: Rgba::WHITE,
    ..STYLE
};

fn as_on_android() -> TextSystem {
    TextSystem::new().with_platform(Platform {
        letter_gamma: Some(1.4),
        ..Platform::default()
    })
}

fn gray(light: u8) -> Rgba {
    Rgba::rgb(light, light, light)
}

fn regions(system: &mut TextSystem, scene: &mut Scene, color: Rgba) -> Vec<[u16; 4]> {
    let paragraph = system.paragraph("Sage&", TextStyle { color, ..STYLE });
    let letters = emitted(system, &paragraph, scene).into_iter();
    letters.map(|(_, style)| style.atlas).collect()
}

fn coverage(system: &mut TextSystem, scene: &mut Scene, color: Rgba) -> Vec<u8> {
    let regions = regions(system, scene, color).into_iter();
    let texels = regions.flat_map(|region| scene.atlas.texels().rows(region.into()));
    texels.flatten().copied().collect()
}

#[test]
fn dark_letters_have_lighter_edges_than_light_ones() {
    let (mut system, mut scene) = (as_on_android(), Scene::new());
    let dark = coverage(&mut system, &mut scene, Rgba::BLACK);
    let light = coverage(&mut system, &mut scene, Rgba::WHITE);
    let plain = coverage(&mut TextSystem::new(), &mut Scene::new(), Rgba::BLACK);

    assert_eq!([dark.len(), light.len()], [plain.len(); 2]);
    for ((dark, light), plain) in dark.iter().zip(&light).zip(&plain) {
        match plain {
            0 | 255 => assert_eq!([dark, light], [plain; 2]),
            _ => assert!(dark <= plain && plain <= light, "{dark} {plain} {light}"),
        }
    }
    let ink = |texels: &[u8]| texels.iter().map(|texel| u32::from(*texel)).sum::<u32>();
    assert!(ink(&dark) * 21 < ink(&plain) * 20 && ink(&plain) * 21 < ink(&light) * 20);
}

#[test]
fn letters_drawn_into_memory_have_the_tone_of_their_color() {
    let ink = |mut system: TextSystem, color| {
        let paragraph = system.paragraph("Sage&", TextStyle { color, ..STYLE });
        let area = [[-100; 2], [1_000; 2]];
        let drawn = system.draw(&paragraph, 0..1, 1.0, area, Vec::new());
        drawn.levels.into_iter().map(u32::from).sum::<u32>()
    };
    let dark = ink(as_on_android(), Rgba::BLACK);
    let light = ink(as_on_android(), Rgba::WHITE);
    let plain = ink(TextSystem::new(), Rgba::BLACK);
    assert!(dark * 21 < plain * 20 && plain * 21 < light * 20);
}

#[test]
fn colors_of_one_tone_share_their_letters() {
    let (mut system, mut scene) = (as_on_android(), Scene::new());
    let mut regions = |color| regions(&mut system, &mut scene, color);

    assert_eq!(regions(gray(0)), regions(gray(31)));
    assert_ne!(regions(gray(31)), regions(gray(32)));
    assert_eq!(regions(Rgba::rgb(0, 0, 255)), regions(Rgba::BLACK));
    assert_eq!(regions(Rgba::WHITE.with_opacity(0.2)), regions(Rgba::WHITE));
}

#[test]
fn all_colors_share_their_letters_where_the_platform_has_no_gamma() {
    let (mut system, mut scene) = (TextSystem::new(), Scene::new());
    let mut regions = |color| regions(&mut system, &mut scene, color);

    assert_eq!(regions(Rgba::BLACK), regions(Rgba::WHITE));
}

#[test]
fn each_part_of_a_text_has_the_tone_of_its_own_color() {
    let (mut system, mut scene) = (as_on_android(), Scene::new());
    let mut paragraph = Paragraph::new(STYLE);
    let white = Span {
        color: Some(Rgba::WHITE),
        ..Span::default()
    };
    let parts = vec![(1, Span::default()), (2, white), (3, Span::default())];
    system.set_spans(&mut paragraph, "aaa", parts, STYLE);
    let in_parts = emitted(&mut system, &paragraph, &mut scene);
    let [first, second, third] = [0, 1, 2].map(|at| in_parts[at].1.atlas);
    let alone = system.paragraph("a", IN_WHITE);
    let alone = emitted(&mut system, &alone, &mut scene)[0].1.atlas;

    assert_eq!([first, second], [third, alone]);
    assert_ne!(first, second);
}

#[test]
fn an_icon_has_one_picture_for_all_colors() {
    let (mut system, mut scene) = (as_on_android(), Scene::new());
    let mut paragraph = Paragraph::new(STYLE);
    let mut region = |style| {
        system.set_icon(&mut paragraph, DOT, style);
        emitted(&mut system, &paragraph, &mut scene)[0].1.atlas
    };

    assert_eq!(region(STYLE), region(IN_WHITE));
}

#[test]
fn a_new_color_asks_for_other_letters_only_in_another_tone() {
    let system = &mut as_on_android();
    let mut paragraph = system.paragraph("Sage&", STYLE);
    assert!(!system.recolor(&mut paragraph, gray(20)));
    assert!(system.recolor(&mut paragraph, gray(140)));
    assert_eq!(paragraph.color(), gray(140));
    system.set_icon(&mut paragraph, DOT, STYLE);
    assert!(!system.recolor(&mut paragraph, Rgba::WHITE));

    let system = &mut TextSystem::new();
    let mut paragraph = system.paragraph("Sage&", STYLE);
    assert!(!system.recolor(&mut paragraph, Rgba::WHITE));
    system.set_spans(&mut paragraph, "ab", vec![(1, Span::default())], STYLE);
    assert!(system.recolor(&mut paragraph, Rgba::WHITE));
}
