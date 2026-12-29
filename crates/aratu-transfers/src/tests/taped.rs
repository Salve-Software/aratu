//! An app that brings a film from a real server in real time, and is played again from its tape.

use std::time::Duration;

use aratu_system::local_directory;
use aratu_ui::net::Request;
use aratu_ui::{Element, Input, Lived, Pointer, Replay, tape_live};

use super::*;
use crate::test_server::{Server, send_film};

const SHORT: usize = 40_000;
// A session of these tests has room for a megabyte of files.
const TOO_LONG: usize = 1_300_000;
const NOBODYS_BUSINESS: &str = "7f3a-of-ana";

fn button_at(row: f32, millis: u64) -> [(Duration, Input); 2] {
    let (x, y, pointer) = (20.0, row * 30.0 + 15.0, Pointer::Touch(1));
    let time = Duration::from_millis(millis);
    let up = time + Duration::from_millis(40);
    [
        (time, Input::Down { x, y, pointer }),
        (up, Input::Up { x, y, pointer }),
    ]
}

fn screen(address: &str) -> Element {
    let address = address.to_owned();
    let film = move || {
        let request = Request::get(format!("{address}?token={NOBODYS_BUSINESS}"));
        let request = request.header("Authorization", format!("Bearer {NOBODYS_BUSINESS}"));
        download(request, local_directory().join("film")).title("Harbor")
    };
    let (stated, removed) = (film.clone(), film.clone());
    column()
        .child(text(move || told(stated())).height(30.0))
        .child(button("Start", move || film().start()))
        .child(button("Remove", move || removed().remove()))
}

fn has(tape: &[u8], text: &str) -> bool {
    tape.windows(text.len()).any(|part| part == text.as_bytes())
}

fn is_played_as_it_was<const LENGTH: usize>() {
    let server = Server::new(|_, head, out| send_film(LENGTH, LENGTH, head, out));
    let address = format!("http://{}/film", server.address);
    let app = move || {
        let address = address.clone();
        aratu_ui::run(Config::default(), move || screen(&address))
    };
    let folder = local_directory();
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("the folder of this program");
    let scripts = [button_at(1.0, 100).to_vec(), button_at(2.0, 300).to_vec()];
    let expected = ["Done 100 %", "Idle 0 %"];
    for (script, expected) in scripts.into_iter().zip(expected) {
        let length = Duration::from_millis(900);
        let Lived { tape, read, .. } = tape_live([300.0, 200.0], script, length, app.clone());
        assert_eq!(read[0].trim(), expected);
        assert!(has(&tape, "local/film") && !has(&tape, NOBODYS_BUSINESS));
        assert_eq!(tape.len() > LENGTH, LENGTH == SHORT);
        let mut replay = Replay::of(&tape, app.clone()).expect("a tape");
        replay.play();
        assert_eq!(replay.difference(), None);
        assert_eq!(replay.elements()[0].label, expected);
    }
    assert_eq!(server.asked().len(), 1, "an app that is played asks nobody");
    fs::remove_dir_all(folder).expect("the folder of this program");
}

#[test]
fn a_session_has_the_film_and_not_who_asked_for_it() {
    is_played_as_it_was::<SHORT>();
    is_played_as_it_was::<TOO_LONG>();
}
