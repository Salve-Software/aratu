use aratu_ui::canvas::Stroke;
use aratu_ui::{Headless, Rgba, signal};

use super::*;

fn pixel_at(app: &mut Headless, [x, y]: [f32; 2]) -> [u8; 4] {
    let picture = app.picture();
    let [x, y] = [x, y].map(|side| (side * 2.0) as usize);
    let at = (y * picture.width() as usize + x) * 4;
    picture.pixels()[at..at + 4].try_into().expect("four bytes")
}

#[test]
fn a_line_and_an_area_are_where_their_places_are() {
    const INK: Rgba = Rgba::rgb(20, 60, 160);
    const FILL: Rgba = Rgba::rgb(240, 200, 20);
    let place = |latitude, longitude| Place::new(latitude, longitude);
    let (first, last) = (place(-27.590, -48.556), place(-27.602, -48.540));
    let zone = [
        place(-27.600, -48.560),
        place(-27.600, -48.552),
        place(-27.606, -48.556),
    ];
    let (mut app, camera) = open_with(colored, move |map| {
        map.area(zone.to_vec(), FILL)
            .line(vec![first, last], Stroke::new(6.0), INK)
    });
    let is_there = |app: &mut Headless| {
        let middle = |one: Place, other: Place| {
            let [one, other] = [one, other].map(|place| camera.point_of(place));
            [0, 1].map(|axis| f32::midpoint(one[axis], other[axis]))
        };
        let on_the_line = pixel_at(app, middle(first, last));
        let in_the_zone = pixel_at(
            app,
            middle(place(-27.6005, -48.556), place(-27.604, -48.556)),
        );
        (on_the_line, in_the_zone) == (INK.0, FILL.0)
    };
    app.settle();
    assert!(is_there(&mut app), "as the map opens");
    app.press([200.0, 400.0]);
    for step in 0..20 {
        app.move_finger([200.0 - 4.0 * step as f32, 400.0 + 3.0 * step as f32], 0.03);
        assert!(is_there(&mut app), "while it is dragged, at {step}");
    }
    app.lift();
    app.settle();
    camera.go_to(harbor(), 14.2);
    for step in 0..20 {
        app.advance(0.03);
        assert!(is_there(&mut app), "on its way, at {step}");
    }
    camera.turn_to(70.0);
    app.settle();
    assert!(is_there(&mut app), "turned");
}

#[test]
fn a_line_is_as_wide_and_sharp_once_the_map_rests() {
    const INK: Rgba = Rgba::rgb(20, 60, 160);
    let (mut app, camera) = open_with(colored, |map| {
        let east = |longitude| Place::new(harbor().latitude, longitude);
        map.line(vec![east(-49.0), east(-48.0)], Stroke::new(8.0), INK)
    });
    let width = |app: &mut Headless| {
        let ink = (600..800).filter(|y| pixel_at(app, [100.0, *y as f32 / 2.0]) == INK.0);
        ink.count()
    };
    app.settle();
    assert_eq!(width(&mut app), 16, "8 points, of 2 pixels");
    camera.set(harbor(), 14.0);
    app.advance(0.2);
    app.settle();
    assert_eq!(width(&mut app), 16);
}

#[test]
fn a_line_goes_on_wherever_the_map_is_dragged() {
    const INK: Rgba = Rgba::rgb(200, 30, 60);
    let (mut app, _) = open_with(colored, move |map| {
        let east = |longitude| Place::new(harbor().latitude, longitude);
        map.line(vec![east(-60.0), east(-40.0)], Stroke::new(8.0), INK)
    });
    app.settle();
    for _ in 0..4 {
        app.drag([370.0, 350.0], [20.0, 350.0], 0.25);
        app.settle();
        let picture = app.picture();
        let at = |x: usize| (700 * 780 + x) * 4;
        let has_ink = |x: usize| picture.pixels()[at(x)..at(x) + 4] == INK.0;
        assert!((0..780).step_by(20).all(has_ink));
    }
}

#[test]
fn a_zone_that_changes_while_it_is_drawn_is_drawn_again() {
    const DAY: Rgba = Rgba::rgb(240, 240, 240);
    const NIGHT: Rgba = Rgba::rgb(20, 20, 20);
    let color = signal(DAY);
    let (mut app, _) = open_with(colored, move |map| {
        let corners = [
            (-27.0, -49.0),
            (-27.0, -48.0),
            (-28.0, -48.0),
            (-28.0, -49.0),
        ];
        let corners = corners.map(|(latitude, longitude)| Place::new(latitude, longitude));
        map.area(corners.to_vec(), color)
    });
    color.set(NIGHT);
    app.advance(0.02);
    app.settle();
    assert_eq!(pixels_other_than(&mut app, NIGHT), 0);
    app.set_size(700.0, 390.0);
    app.settle();
    assert_eq!(pixels_other_than(&mut app, NIGHT), 0);
}
