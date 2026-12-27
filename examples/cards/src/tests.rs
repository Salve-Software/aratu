use aratu::Headless;

use super::{Arguments, Deck, run, screen};

fn numbers(app: &Headless) -> Vec<u32> {
    let labels = app.read().into_iter();
    labels.filter_map(|label| label.parse().ok()).collect()
}

#[test]
fn cards_are_shuffled_sorted_removed_and_added() {
    let deck = Deck::new(12);
    let mut app = Headless::new(402.0, 874.0, 3.0, move || screen(deck));
    let sorted: Vec<u32> = (1..=12).collect();
    assert_eq!(numbers(&app), sorted);

    app.tap("Shuffle");
    app.settle();
    assert_ne!(numbers(&app), sorted);
    app.tap("Sort");
    app.settle();
    assert_eq!(numbers(&app), sorted);

    app.tap("7");
    app.settle();
    assert_eq!(numbers(&app).len(), 11);
    assert!(app.read().contains(&"11 on the table".to_owned()));
    app.tap("Add");
    app.settle();
    assert!(numbers(&app).contains(&13));
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    aratu::explorer::explore(|| run(Arguments::from_script(None)));
}
