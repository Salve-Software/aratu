//! What a session tells of itself.

use super::*;

#[test]
fn a_story_has_what_was_touched_and_what_it_changed() {
    let done = tap(60, 20.0, 20.0)
        .into_iter()
        .chain(tap(200, 60.0, 60.0))
        .chain([letters(260, "Sa"), letters(280, "lt")])
        .chain(tap(420, 280.0, 100.0));
    let tape = used(shop_app, done, 600);
    let mut replay = Replay::of(&tape, shop_app).expect("a tape");
    let story = replay.story();
    let told: Vec<String> = story.iter().map(ToString::to_string).collect();
    println!("{}", told.join("\n"));
    let whats: Vec<&str> = story.iter().map(|event| event.what.as_str()).collect();
    let today = crate::Moment::now().date().to_string();
    let opens = format!("the app opens, 300 × 400, at {today} ");
    assert!(whats[0].starts_with(&opens), "{}", whats[0]);
    assert!(whats[1].starts_with("taps the text \"Add\" (crates/aratu-ui/src/tests/tape.rs:"));
    assert_eq!(story[1].came, ["Item 3"]);
    assert!(whats[2].starts_with("taps the field \"Name\""));
    assert_eq!(whats[3], "types \"Salt\"");
    assert!(whats[4].starts_with("taps the text \"Remove\""));
    assert_eq!(story[4].went, ["Milk"]);
    assert_eq!(story.len(), 5);
}
