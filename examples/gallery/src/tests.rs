use aratu::{Headless, Stack};

use super::{Screen, app};

fn open() -> Headless {
    let mut app = Headless::new(402.0, 874.0, 1.0, || app(Stack::new(Screen::Grid), 60));
    app.settle();
    app
}

fn pictures(app: &Headless) -> Vec<[f32; 4]> {
    let scene = app.scene();
    let layers = scene.order().iter().map(|id| scene[*id].placement());
    let layers = layers.zip(scene.order().iter().map(|id| &scene[*id].pictures));
    let mut shown = Vec::new();
    for (place, pictures) in layers.filter(|(place, _)| place.opacity > 0.0) {
        let ([x, y], [wider, taller]) = (place.offset, place.stretch);
        for rect in pictures.rects().iter().filter(|rect| rect.w > 0.0) {
            shown.push([rect.x + x, rect.y + y, rect.w + wider, rect.h + taller]);
        }
    }
    shown
}

fn is_near(one: [f32; 4], other: [f32; 4]) -> bool {
    one.iter()
        .zip(other)
        .all(|(one, other)| (one - other).abs() <= 1.0)
}

#[test]
fn a_picture_flies_to_its_screen_and_back_to_its_place_in_the_grid() {
    let mut app = open();
    let grid = pictures(&app);
    let [x, y, width, height] = grid[4];
    app.tap_at(x + width / 2.0, y + height / 2.0);
    app.settle();
    let opened = *pictures(&app).last().expect("the picture");
    assert!(app.read().contains(&"Picture 5".to_owned()));
    assert_eq!(opened[0], 0.0);
    assert_eq!(opened[2], 402.0, "as wide as the screen");
    assert!((opened[2] / opened[3] - 4.0 / 3.0).abs() < 0.01, "whole");

    assert!(app.go_back());
    let mut widths = Vec::new();
    while app.read().contains(&"Picture 5".to_owned()) && widths.len() < 200 {
        app.advance(1.0 / 60.0);
        widths.push(pictures(&app).last().expect("the picture")[2]);
    }
    let shrinks = widths.windows(2).all(|pair| pair[1] <= pair[0] + 0.5);
    assert!(shrinks || widths.len() < 3, "{widths:?}");
    app.settle();
    let back = pictures(&app);
    assert_eq!(back.len(), grid.len());
    assert!(
        grid.iter()
            .zip(&back)
            .all(|(one, other)| is_near(*one, *other))
    );
}
