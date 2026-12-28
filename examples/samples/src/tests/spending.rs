use super::{in_light_and_dark, open, save};

#[test]
fn a_lunch_goes_to_its_day_and_to_its_kind() {
    let mut app = open("Spending");
    app.settle();
    let food = |app: &aratu::Headless| {
        let mut texts = app.read().into_iter();
        texts.find(|text| text.starts_with("Food")).expect("a kind")
    };
    let before = food(&app);
    app.tap("Add a lunch");
    app.settle();
    assert_ne!(food(&app), before);
}

#[test]
fn pictures() {
    in_light_and_dark("Spending", |app, look| {
        app.settle();
        save(app, &format!("spending-{look}"));
    });
}
