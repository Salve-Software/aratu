use aratu_ui::Headless;

use super::{Table, screen};

#[test]
fn cards_change_places_come_and_go() {
    let table = Table::new(12);
    let mut app = Headless::new(402.0, 874.0, 3.0, move || screen(table));
    let numbers = |app: &Headless| {
        let read = app.read().into_iter();
        read.filter_map(|label| label.parse::<u32>().ok())
            .collect::<Vec<_>>()
    };
    let dealt: Vec<u32> = (1..=12).collect();
    assert_eq!(numbers(&app), dealt);

    app.tap("Shuffle");
    app.settle();
    assert_ne!(numbers(&app), dealt);
    app.tap("Sort");
    app.settle();
    assert_eq!(numbers(&app), dealt);

    app.tap("7");
    app.settle();
    assert_eq!(numbers(&app).len(), 11);
    assert!(app.read().contains(&"11 on the table".to_owned()));
    app.tap("Add");
    app.settle();
    assert!(numbers(&app).contains(&13));
}
