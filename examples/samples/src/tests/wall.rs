use super::{in_light_and_dark, open, save};

#[test]
fn each_card_is_under_the_shorter_column() {
    let app = open("Wall");
    let place = |label: &str| {
        let [x, y, ..] = app.find(label).expect(label).frame;
        [x, y]
    };
    let [first, second, third] = ["Low tide", "The boat leaves", "Bring the big"].map(place);
    assert_eq!(first[1], second[1]);
    assert_eq!(first[0], third[0], "the first card is the shorter one");
}

#[test]
fn pictures() {
    in_light_and_dark("Wall", |app, look| save(app, &format!("wall-{look}")));
}
