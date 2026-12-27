use aratu::media::playing;

use super::{in_light_and_dark, open, save};

#[test]
fn the_clips_on_the_screen_play_with_no_sound() {
    let mut app = open("Clips");
    app.advance(1.0);
    let volumes: Vec<_> = playing().into_iter().map(|it| it.volume).collect();
    assert!(!volumes.is_empty() && volumes.iter().all(|volume| *volume == 0.0));
    app.tap("Listen to Low tide");
    app.settle();
    let is_heard = playing().into_iter().filter(|it| it.volume > 0.0);
    assert_eq!(is_heard.count(), 1);
    app.tap("Mute Low tide");
}

#[test]
fn pictures() {
    in_light_and_dark("Clips", |app, look| save(app, &format!("clips-{look}")));
}
