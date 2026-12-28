use aratu_ui::{Rgba, Signal, text};

use super::pins::dot;
use super::*;

#[test]
fn pins_that_would_lie_on_each_other_are_one_until_they_are_tapped() {
    let boats = [
        (1, Place::new(-27.5900, -48.5500)),
        (2, Place::new(-27.5903, -48.5502)),
        (3, Place::new(-27.5901, -48.5506)),
        (4, Place::new(-27.6050, -48.5400)),
    ];
    let (mut app, camera) = open_with(colored, move |map| {
        let pin = |boat: Signal<(i32, Place)>| {
            let name = move || format!("Boat {}", boat.get().0);
            dot(Rgba::BLACK).accessibility_label(name).on_tap(|| ())
        };
        map.pins(boats.to_vec(), |boat| boat.0, |boat| boat.1, pin)
            .in_clusters(|count| text(count).padding(12.0).background(Rgba::WHITE))
    });
    app.settle();
    let shown = app.read();
    assert!(
        shown.contains(&"3".to_owned()) && shown.contains(&"Boat 4".to_owned()),
        "{shown:?}"
    );
    assert_eq!(app.find("Boat 1"), None);
    app.tap("3");
    app.settle();
    assert!(camera.zoom() > 15.0, "{}", camera.zoom());
    let shown = app.read();
    assert!(
        ["Boat 1", "Boat 2", "Boat 3"]
            .iter()
            .all(|boat| shown.contains(&(*boat).to_owned())),
        "{shown:?}"
    );
}
