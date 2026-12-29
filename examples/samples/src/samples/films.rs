//! Films to see without a network. They come while another app is open too, and after this one has ended.

use aratu::prelude::*;
use aratu::system::local_directory;
use aratu::transfers::{Bytes, State, Transfer, download};

const FILMS: [(&str, &str); 3] = [
    ("Low tide", "https://tides.example/low.mp4"),
    ("The boat comes in", "https://tides.example/boat.mp4"),
    ("Crabs", "https://tides.example/crabs.mp4"),
];

pub(crate) fn sample() -> Element {
    page("Films").children(FILMS.map(film_row)).into()
}

fn film_row((name, address): (&'static str, &'static str)) -> Element {
    let file = local_directory().join(format!("films/{name}.mp4"));
    let film = download(address, file).title(name);
    let icon = move || next_step(&film.state()).0;
    let label = move || format!("{} {name}", next_step(&film.state()).1);
    let button = icon_button(icon, label, move || go_on(film));
    let is_begun = move || !matches!(film.state(), State::Idle | State::Done);
    let bar = move || progress_bar(move || film.progress());
    list_row(name)
        .subtitle(move || told(film))
        .below(show(is_begun, bar))
        .trailing(button)
        .into()
}

fn next_step(state: &State) -> (Icon, &'static str) {
    match state {
        State::Idle => (icons::DOWNLOAD, "Get"),
        State::Waiting | State::Going => (icons::PAUSE, "Stop"),
        State::Stopped | State::Failed(_) => (icons::DOWNLOAD, "Go on with"),
        State::Done => (icons::DELETE, "Delete"),
    }
}

fn go_on(film: Transfer) {
    match film.state() {
        State::Idle | State::Stopped | State::Failed(_) => film.start(),
        State::Waiting | State::Going => film.stop(),
        State::Done => film.remove(),
    }
}

fn told(film: Transfer) -> String {
    let Bytes { done, whole } = film.bytes();
    let there = match whole {
        Some(whole) => format!("{} of {} MB", megabytes(done), megabytes(whole)),
        None => format!("{} MB", megabytes(done)),
    };
    match film.state() {
        State::Idle => "Not on this phone".into(),
        State::Waiting => format!("{there}, waits for a network"),
        State::Going => there,
        State::Stopped => format!("{there}, stopped"),
        State::Done => format!("On this phone, {} MB", megabytes(done)),
        State::Failed(error) => format!("{there}, {error}"),
    }
}

fn megabytes(bytes: u64) -> String {
    number(bytes as f64 / 1e6, 1)
}
