use super::{in_light_and_dark, open, save};

#[test]
fn a_name_is_chosen_while_it_is_typed_and_sent_as_one() {
    let mut app = open("Comments");
    app.settle();
    app.tap("Write a comment");
    app.type_text("Ask @an");
    app.settle();
    let offered = |name: &str| app.read().iter().any(|it| it == name);
    assert_eq!(["Ana", "Andrew", "Bruno"].map(offered), [true, true, false]);
    app.tap("Ana");
    app.type_text("for the key");
    app.tap("Send");
    app.settle();
    let read = app.read();
    assert!(
        read.iter().any(|it| it == "Ask @Ana for the key"),
        "{read:?}"
    );
    app.tap("@Ana");
    app.settle();
    assert!(app.find("Ana was here at five").is_some());
}

#[test]
fn a_box_in_a_comment_is_checked() {
    let mut app = open("Comments");
    app.settle();
    let is_done = |app: &aratu::Headless| app.find("Two lamps").expect("a box").state.checked;
    assert_eq!(is_done(&app), Some(false));
    app.tap("Two lamps");
    assert_eq!(is_done(&app), Some(true));
}

#[test]
fn pictures() {
    in_light_and_dark("Comments", |app, look| {
        app.set_keyboard(300.0);
        app.settle();
        app.tap("Write a comment");
        for letter in "With *Clara*, or @a".chars() {
            app.type_text(&letter.to_string());
        }
        app.settle();
        save(app, &format!("comments-{look}"));
    });
}
