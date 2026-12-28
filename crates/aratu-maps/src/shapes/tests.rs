use aratu_geo::Place;
use aratu_ui::canvas::{Canvas, Path};
use aratu_ui::images::draw;
use aratu_ui::{Image, Rect};

use super::*;

const ROOM: [f32; 2] = [390.0, 700.0];
const SCALE: f32 = 2.0;

fn look() -> Look {
    Look {
        middle: Place::new(-27.5954, -48.5480).into(),
        zoom: 13.0,
        bearing: 0.3,
    }
}

fn at(spot: [f64; 2]) -> Point {
    look().at(spot)
}

fn order(cells: Cells) -> Order {
    Order {
        look: look(),
        cells,
        made: None,
        scale: SCALE,
        place: std::convert::identity,
    }
}

// All that is seen, from the parts of a drawing.
fn together(parts: &[Part]) -> Image {
    draw(ROOM, SCALE, |canvas| {
        for Part { image, frame, .. } in parts {
            let [x, y] = [frame.x + ROOM[0] / 2.0, frame.y + ROOM[1] / 2.0];
            canvas.image(image, Rect::new(x, y, frame.w, frame.h));
        }
    })
}

fn expect_alike(one: &Image, other: &Image, slack: u8) {
    let (one, other) = (one.pixels(), other.pixels());
    let off = one
        .iter()
        .zip(&*other)
        .map(|(one, other)| one.abs_diff(*other));
    let off: Vec<_> = off.enumerate().filter(|(_, off)| *off > slack).collect();
    assert!(
        off.is_empty(),
        "{} of {}: {:?}",
        off.len(),
        one.len(),
        off.first()
    );
}

fn way(count: usize) -> Vec<[f64; 2]> {
    let spot = |step: usize| {
        let part = step as f64 / count as f64;
        [
            600.0 * (part * 9.0).sin(),
            -500.0 + 1_000.0 * part + 60.0 * (part * 31.0).cos(),
        ]
    };
    (0..=count).map(spot).collect()
}

fn in_view(spot: [f64; 2]) -> [f32; 2] {
    [0, 1].map(|axis| spot[axis] as f32 + ROOM[axis] / 2.0)
}

#[test]
fn a_drawing_in_cells_looks_as_one_that_is_whole() {
    let blue = Rgba::new(20, 60, 160, 180);
    let zone = [
        [-300.0, -220.0],
        [120.0, -340.0],
        [150.0, 100.0],
        [-20.0, 30.0],
        [-160.0, 330.0],
    ];
    let strokes = [
        Stroke::new(6.0).rounded(),
        Stroke::new(3.0),
        Stroke::new(5.0).dashed([14.0, 9.0]),
    ];
    for stroke in strokes {
        let shapes = [
            Shape {
                points: zone.map(at).to_vec(),
                ink: Ink::Area(blue.with_opacity(0.4)),
            },
            Shape {
                points: way(40).into_iter().map(at).collect(),
                ink: Ink::Line(stroke.clone(), blue),
            },
        ];
        let parts = paint(&shapes, &order(cells_seen(look(), look(), ROOM, 0.0)));
        let whole = draw(ROOM, SCALE, |canvas: &mut Canvas| {
            canvas.fill(&Path::line(zone.map(in_view)), blue.with_opacity(0.4));
            canvas.stroke(&Path::line(way(40).into_iter().map(in_view)), stroke, blue);
        });
        expect_alike(&together(&parts), &whole, 3);
    }
}

#[test]
fn what_is_of_one_color_is_a_pixel_and_what_is_clear_is_nothing() {
    let cells = cells_seen(look(), look(), ROOM, 0.0);
    let around = [
        [-900.0, -900.0],
        [900.0, -900.0],
        [900.0, 900.0],
        [-900.0, 900.0],
    ];
    let area = |points: &[[f64; 2]]| Shape {
        points: points.iter().map(|spot| at(*spot)).collect(),
        ink: Ink::Area(Rgba::BLACK),
    };
    let parts = paint(&[area(&around)], &order(cells));
    let rows = cells.rows().count();
    assert_eq!(parts.len(), rows, "one for each row");
    assert!(parts.iter().all(|part| part.image.width() == 1));

    let away = around.map(|[x, y]| [x + 5_000.0, y]);
    assert!(paint(&[area(&away)], &order(cells)).is_empty());
    let line = Shape {
        points: vec![at([-400.0, 10.0]), at([400.0, 10.0])],
        ink: Ink::Line(Stroke::new(4.0), Rgba::BLACK),
    };
    let parts = paint(&[line], &order(cells));
    let bytes: usize = parts.iter().map(|part| part.image.byte_len()).sum();
    let whole = (ROOM[0] * ROOM[1] * SCALE * SCALE * 4.0) as usize;
    assert!(bytes < whole / 20, "{bytes} of {whole} bytes");
}

#[test]
fn a_line_to_a_place_far_away_is_as_straight() {
    let line = |far: f64| Shape {
        points: vec![at([-far, -far / 2.0]), at([far, far / 2.0])],
        ink: Ink::Line(Stroke::new(4.0), Rgba::BLACK),
    };
    let cells = cells_seen(look(), look(), ROOM, 0.0);
    let [near, far] = [1_000.0, 400_000.0].map(|far| together(&paint(&[line(far)], &order(cells))));
    expect_alike(&near, &far, 40);
}

#[test]
fn only_what_is_missing_is_made() {
    let line = [Shape {
        points: vec![at([-2_000.0, 0.0]), at([2_000.0, 0.0])],
        ink: Ink::Line(Stroke::new(4.0), Rgba::BLACK),
    }];
    let made = cells_seen(look(), look(), ROOM, 0.0);
    let cells = cells_seen(look(), look().dragged([-200.0, 0.0]), ROOM, 0.0);
    let more = Order {
        made: Some(made),
        ..order(cells)
    };
    let (all, more) = (paint(&line, &order(cells)), paint(&line, &more));
    assert!(!more.is_empty() && more.len() < all.len());
    assert!(
        more.iter()
            .all(|part| !part.is_in(made) && all.contains(part))
    );
}
