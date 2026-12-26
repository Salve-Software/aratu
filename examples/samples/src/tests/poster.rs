use super::{in_light_and_dark, open, save};

#[test]
fn the_words_are_at_the_bottom_of_the_picture_and_the_button_at_that_of_the_screen() {
    let app = open("Poster");
    let bottom_of = |label: &str| {
        let [_, y, _, height] = app.find(label).expect(label).frame;
        y + height
    };
    assert!(bottom_of("Every Saturday") < bottom_of("2 hours"));
    assert!(
        (760.0..810.0).contains(&bottom_of("Book")),
        "over the bar of the system"
    );
}

#[test]
fn pictures() {
    in_light_and_dark("Poster", |app, look| save(app, &format!("poster-{look}")));
}
