use aratu_scene::{Rgba, Scene};

use super::{STYLE, inks_at};
use crate::{Align, Ink, Paragraph, PixelArea, TextStyle, TextSystem};
use aratu_vector::{Affine, PathCommand, Rasterizer};

const SCALE: f32 = 2.0;
const EVERYWHERE: PixelArea = [[-10_000; 2], [10_000; 2]];

fn levels_at(drawn: &crate::DrawnText, [x, y]: [i32; 2]) -> u8 {
    let [low, high] = drawn.area;
    let is_inside = (low[0]..high[0]).contains(&x) && (low[1]..high[1]).contains(&y);
    let at = || ((y - low[1]) * (high[0] - low[0]) + x - low[0]) as usize;
    if is_inside { drawn.levels[at()] } else { 0 }
}

fn draw(system: &mut TextSystem, paragraph: &Paragraph, area: PixelArea) -> crate::DrawnText {
    system.draw(paragraph, 0..paragraph.rows(), SCALE, area, Vec::new())
}

#[test]
fn letters_are_those_that_a_scene_gets() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        align: Align::Center,
        ..STYLE
    };
    let paragraph = system.paragraph("Low tide\nat 14:20", style);
    let drawn = draw(&mut system, &paragraph, EVERYWHERE);
    let mut scene = Scene::new();
    let mut covered = 0;
    for (rect, ink) in inks_at(SCALE, &mut system, &paragraph, &mut scene) {
        let Ink::Mask(style) = ink else {
            panic!("a color glyph");
        };
        let [left, top] = [rect.x, rect.y].map(|side| (side * SCALE).round() as i32);
        let rows = scene.atlas.texels().rows(style.atlas.into());
        for (row, levels) in rows.enumerate() {
            for (column, level) in levels.iter().enumerate() {
                let found = levels_at(&drawn, [left + column as i32, top + row as i32]);
                assert!(found >= *level, "{found} and {level}");
                covered += u64::from(*level);
            }
        }
    }
    let total: u64 = drawn.levels.iter().map(|level| u64::from(*level)).sum();
    assert!(
        total.abs_diff(covered) * 200 < covered,
        "{total}, {covered}"
    );
    assert!(drawn.is_whole && drawn.pictures.is_empty());
}

#[test]
fn only_what_is_in_an_area_is_drawn() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("Harbor", STYLE);
    let whole = draw(&mut system, &paragraph, EVERYWHERE);
    let [low, high] = whole.area;
    let part = [[low[0] + 7, low[1] + 3], [high[0] - 9, high[1] + 50]];
    let cut = draw(&mut system, &paragraph, part);
    assert_eq!(cut.area, [part[0], [part[1][0], high[1]]]);
    assert!(whole.is_whole && !cut.is_whole);
    for y in part[0][1]..high[1] {
        for x in part[0][0]..part[1][0] {
            assert_eq!(levels_at(&cut, [x, y]), levels_at(&whole, [x, y]));
        }
    }
    let nothing = draw(&mut system, &paragraph, [[900; 2], [950; 2]]);
    assert!(nothing.levels.is_empty() && !nothing.is_whole);
    let blank = system.paragraph(" ", STYLE);
    let blank = draw(&mut system, &blank, EVERYWHERE);
    assert!(blank.levels.is_empty() && blank.is_whole);
}

#[test]
fn letters_that_are_drawn_stay_out_of_the_scene_of_the_others() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let paragraph = system.paragraph("Harbor", STYLE);
    let before = inks_at(SCALE, &mut system, &paragraph, &mut scene);
    scene.atlas.take_dirty();
    let known = system.glyphs.len();
    let other = system.paragraph("Quay 17", STYLE);
    let first = draw(&mut system, &other, EVERYWHERE);
    system.forget_drawn();
    assert_eq!(draw(&mut system, &other, EVERYWHERE), first);
    assert_eq!(system.glyphs.len(), known);
    assert_eq!(inks_at(SCALE, &mut system, &paragraph, &mut scene), before);
    assert!(!scene.atlas.is_dirty());
}

#[test]
fn memory_of_before_is_used_again() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("14.3", STYLE);
    let other = system.paragraph("14.5", STYLE);
    let drawn = draw(&mut system, &paragraph, EVERYWHERE);
    let anew = draw(&mut system, &other, EVERYWHERE);
    let mut levels = drawn.levels;
    levels.reserve(500);
    let place = levels.as_ptr();
    let again = system.draw(&other, 0..1, SCALE, EVERYWHERE, levels);
    assert_eq!(again.levels.as_ptr(), place);
    assert_eq!(again, anew);
}

#[test]
#[cfg(target_vendor = "apple")]
fn letters_in_color_are_pictures_beside_the_others() {
    let mut system = super::with_pictures();
    let paragraph = system.paragraph("Sun \u{2600}\u{fe0f}", TextStyle::new(20.0, Rgba::BLACK));
    let drawn = draw(&mut system, &paragraph, EVERYWHERE);
    let [([low, high], image)] = &drawn.pictures[..] else {
        panic!("{:?}", drawn.pictures);
    };
    assert!(low[0] >= drawn.area[1][0], "after the letters");
    assert!((high[0] - low[0]).abs_diff(image.width() as i32) <= 1);
    assert!(drawn.is_whole);
}

#[test]
fn outlines_are_where_the_letters_are_drawn() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("Low\ntide", STYLE);
    let baseline = paragraph.baseline() * SCALE;
    let steps = system.outline(&paragraph);
    let mut rasterizer = Rasterizer::default();
    let down = Affine::translate([0.0, baseline.round()]);
    rasterizer.begin(down.after(&Affine::scale(SCALE)));
    for step in &steps {
        rasterizer.push(*step);
    }
    let mask = rasterizer.mask(1_000).expect("letters");
    let drawn = draw(&mut system, &paragraph, EVERYWHERE);
    let [low, high] = drawn.area;
    assert!((mask.left - low[0]).abs() <= 1 && (mask.top - low[1]).abs() <= 1);
    let end = [mask.left + mask.width as i32, mask.top + mask.height as i32];
    assert!((end[0] - high[0]).abs() <= 1 && (end[1] - high[1]).abs() <= 1);
    let sum = |levels: &[u8]| levels.iter().map(|level| u64::from(*level)).sum::<u64>();
    let (outlined, drawn) = (sum(mask.texels), sum(&drawn.levels));
    assert!(outlined.abs_diff(drawn) * 50 < drawn, "{outlined}, {drawn}");
    let starts = steps
        .iter()
        .filter(|step| matches!(step, PathCommand::Move(_)));
    assert_eq!(starts.count(), 10, "one for each contour, and the dot");
}
