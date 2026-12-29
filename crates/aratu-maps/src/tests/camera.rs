use aratu_ui::Insets;

use super::*;

#[test]
fn all_places_are_seen_beside_what_lies_over_the_map() {
    let (mut app, camera) = open(colored);
    let places = [(-27.43, -48.40), (-27.60, -48.55), (-27.78, -48.51)];
    let places = places.map(|(latitude, longitude)| Place::new(latitude, longitude));
    let over = Insets {
        bottom: 300.0,
        ..Insets::all(20.0)
    };
    camera.show(places, over);
    app.settle();
    for place in places {
        let [x, y] = camera.point_of(place);
        assert!(
            (19.0..=371.0).contains(&x) && (19.0..=401.0).contains(&y),
            "{x}, {y}"
        );
        assert!(camera.bounds().contains(place));
    }
    camera.show([harbor()], over);
    app.settle();
    assert_eq!(
        camera.zoom(),
        16.0,
        "one place alone is seen with its streets"
    );
}
