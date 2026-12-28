//! Plays a session again instead of opening a window, for `aratu replay`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, process};

use aratu_dev::{MOMENT_VARIABLE, PICTURES_VARIABLE, REPLAY_VARIABLE};
use aratu_ui::{Config, Element, Replay};

pub(crate) fn asked() -> Option<PathBuf> {
    env::var_os(REPLAY_VARIABLE).map(PathBuf::from)
}

pub(crate) fn tell(session: &Path, config: Config, root: impl FnOnce() -> Element + 'static) {
    let opening = RefCell::new(Some((config, root)));
    let run = move || {
        let (config, root) = opening.take().expect("a session that is played once");
        aratu_ui::run(config, root)
    };
    let mut replay = Replay::try_open(session, run).unwrap_or_else(|error| {
        eprintln!("{}: {error}", session.display());
        process::exit(1);
    });
    let pictures = env::var_os(PICTURES_VARIABLE).map(PathBuf::from);
    let moment = env::var(MOMENT_VARIABLE).ok();
    match moment.and_then(|at| at.parse().ok()) {
        Some(at) => show(
            &mut replay,
            Duration::from_secs_f64(at),
            pictures.as_deref(),
        ),
        None => tell_all(&mut replay, pictures.as_deref()),
    }
}

fn draw(replay: &mut Replay, at: Duration, folder: Option<&Path>) {
    let Some(folder) = folder else { return };
    let file = folder.join(format!("{:07.2}.png", at.as_secs_f64()));
    if let Err(error) = replay.save_picture(&file) {
        eprintln!("cannot write {}: {error}", file.display());
    }
}

fn show(replay: &mut Replay, at: Duration, pictures: Option<&Path>) {
    replay.go_to(at.min(replay.length()));
    for text in replay.read() {
        println!("{text}");
    }
    let at = replay.time();
    draw(replay, at, pictures);
}

fn tell_all(replay: &mut Replay, pictures: Option<&Path>) {
    replay.tell(|event, replay| {
        println!("{event}");
        draw(replay, event.at, pictures);
    });
    let length = replay.length().as_secs_f64();
    println!("{length:8.2} s  the session ends");
    match replay.difference() {
        Some(other) => println!(
            "It is not all as in the session. First, at {:.2} s: {}",
            other.at.as_secs_f64(),
            other.why
        ),
        None => println!(
            "The screen was as in the session, at each of its {} calls",
            replay.calls()
        ),
    }
}
