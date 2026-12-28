use aratu_ui::Rgba;
use aratu_ui::canvas::Stroke;

use super::pins::dot;
use super::*;

#[test]
fn a_map_looks_like_one() {
    let (mut app, camera) = open_with(
        || colored().credit("© Tile makers"),
        |map| {
            let pin = |color| dot(color).border(3.0, Rgba::WHITE).slide([0.0, -0.5]);
            let place = |[latitude, longitude]: [f64; 2]| Place::new(latitude, longitude);
            let way = [
                [-27.602, -48.562],
                [-27.596, -48.552],
                [-27.594, -48.5480],
                [-27.584, -48.5475],
                [-27.575, -48.53],
            ];
            let bay = [
                [-27.605, -48.55],
                [-27.600, -48.535],
                [-27.61, -48.53],
                [-27.62, -48.545],
            ];
            let ink = Rgba::rgb(20, 60, 160);
            map.area(bay.map(place).to_vec(), ink.with_opacity(0.3))
                .line(
                    bay.map(place).to_vec(),
                    Stroke::new(2.0).dashed([6.0, 4.0]),
                    ink,
                )
                .line(way.map(place).to_vec(), Stroke::new(5.0).rounded(), ink)
                .here(|| Some((harbor(), 400.0)))
                .pin(Place::new(-27.59, -48.54), pin(Rgba::rgb(200, 30, 60)))
        },
    );
    app.settle();
    app.save_picture("target/pictures/pins.png")
        .expect("a picture");
    camera.go_to(harbor(), 15.4);
    app.settle();
    camera.turn_to(30.0);
    app.settle();
    app.save_picture("target/pictures/pins-turned.png")
        .expect("a picture");
}
