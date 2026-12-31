//! What a session tells of itself.

use super::*;
use crate::{Curve, Stack, StackTransition, stack};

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

fn paged(closes_in: f32) -> Result<(), Error> {
    run(crate::Config::default(), move || {
        let fade = StackTransition::fade().exit(closes_in, Curve::LINEAR);
        let pages = Stack::new("list").transition(fade);
        stack(pages, move |page| {
            let button = match page {
                "list" => text("Open").on_tap(move || pages.push("item")),
                _ => text("Close").on_tap(move || _ = pages.pop()),
            };
            column().fill().child(button.height(40.0))
        })
    })
}

#[test]
fn a_page_that_closes_more_slowly_now_is_gone_by_the_next_tap() {
    let done = [60, 600, 1_400].map(|at| tap(at, 20.0, 20.0));
    let tape = used(|| paged(0.1), done.into_iter().flatten(), 1_600);
    let mut replay = Replay::of(&tape, || paged(0.6)).expect("a tape");
    let story = replay.story();
    let told: Vec<String> = story.iter().map(ToString::to_string).collect();
    println!("{}", told.join("\n"));
    for (at, name) in [(1, "Open"), (2, "Close"), (3, "Open")] {
        let touched = format!("taps the text {name:?}");
        assert!(story[at].what.starts_with(&touched), "{}", story[at].what);
    }
    assert_eq!(story[2].went, ["Close"]);
}
