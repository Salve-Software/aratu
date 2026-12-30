//! What a phone refused is on the tape of the app, as the app that is played again has another disk.

use std::fs;
use std::time::Duration;

use aratu_system::{data_directory, on_storage_error, persisted};
use aratu_ui::{
    Config, Error, Input, Lived, Pointer, Replay, column, run, signal, tape_live, text,
};

fn app() -> Result<(), Error> {
    run(Config::default(), || {
        let told = signal(Vec::new());
        on_storage_error(move |error| told.update(|told| told.push(error.to_string())));
        let speed = persisted("speed", 3);
        let faster = move || speed.update(|speed| *speed += 1);
        column()
            .child(text("Faster").height(40.0).on_tap(faster))
            .child(text(move || format!("{} knots", speed.get())))
            .child(text(move || told.with(|told| told.join("; "))))
    })
}

#[test]
fn an_app_that_is_played_again_hears_what_it_heard() {
    let folder = data_directory();
    let in_the_way = folder.join("persisted.json");
    fs::create_dir_all(&in_the_way).expect("a folder, which is no file to read");
    let (x, y, pointer) = (10.0, 10.0, Pointer::Touch(1));
    let script = vec![
        (Duration::from_millis(100), Input::Down { x, y, pointer }),
        (Duration::from_millis(140), Input::Up { x, y, pointer }),
    ];
    let Lived { tape, read, .. } = tape_live([600.0, 200.0], script, Duration::from_secs(1), app);
    assert_eq!(read[1].trim(), "4 knots");
    let refused = ["cannot be read", "is not kept"].map(|what| read[2].contains(what));
    assert_eq!(refused, [true, true], "{}", read[2]);
    let mut replay = Replay::of(&tape, app).expect("a tape");
    replay.play();
    assert_eq!(replay.difference(), None);
    assert_eq!(replay.elements()[2].label, read[2].trim());
    fs::remove_dir_all(folder).expect("the folder of this program");
}
