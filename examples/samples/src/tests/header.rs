use aratu::BarIcons;

use super::{in_light_and_dark, open, save};

#[test]
fn the_clock_can_be_read_over_the_picture_and_over_the_page() {
    let mut app = open("Header");
    app.set_size(390.0, 600.0);
    assert_eq!(app.status_bar_icons(), BarIcons::Light);
    app.drag([200.0, 560.0], [200.0, 100.0], 0.5);
    app.settle();
    assert_eq!(app.status_bar_icons(), BarIcons::Dark);
}

#[test]
fn pictures() {
    in_light_and_dark("Header", |app, look| save(app, &format!("header-{look}")));
}
