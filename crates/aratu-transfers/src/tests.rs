//! Transfers of an app without a window, whose servers are those of the test.

#[cfg(target_vendor = "apple")]
mod taped;

use std::fs;
use std::time::Duration;

use aratu_system::data_directory;
use aratu_ui::net::{Response, respond_after, respond_with, take_asked};
use aratu_ui::{Config, Element, Headless, column, text};

use super::*;

const FILM: &str = "https://tide.example/harbor.mp4";

fn film() -> Transfer {
    download(FILM, data_directory().join("films/harbor.mp4"))
}

fn told(transfer: Transfer) -> String {
    let percent = (transfer.progress() * 100.0).round();
    format!("{:?} {percent} %", transfer.state())
}

fn button(name: &'static str, on_tap: impl Fn() + 'static) -> Element {
    text(name).height(30.0).on_tap(on_tap)
}

fn film_app() -> Result<(), aratu_ui::Error> {
    aratu_ui::run(Config::default(), || {
        column()
            .child(text(move || told(film())))
            .child(button("Start", || film().start()))
            .child(button("Stop", || film().stop()))
            .child(button("Remove", || film().remove()))
    })
}

fn body(length: usize) -> Vec<u8> {
    (0..=255).cycle().take(length).collect()
}

fn answer(length: usize) -> Response {
    let length_told = ("Content-Length".into(), length.to_string());
    Response {
        status: 200,
        headers: vec![length_told, ("ETag".into(), "\"7\"".into())],
        body: body(length),
        ..Response::default()
    }
}

#[test]
fn a_file_comes_bit_by_bit_and_is_there_at_the_end() {
    respond_after(Duration::from_secs(10), |_| Ok(answer(100_000)));
    let mut app = Headless::launch(film_app);
    assert!(app.find("Idle 0 %").is_some());
    app.tap("Start");
    app.advance(5.0);
    let read = app.read();
    assert!(
        read[0].starts_with("Going 5") || read[0].starts_with("Going 4"),
        "{read:?}"
    );
    let file = data_directory().join("films/harbor.mp4");
    assert!(!file.exists(), "it appears once it is whole");
    app.settle();
    assert_eq!(app.read()[0], "Done 100 %");
    assert_eq!(fs::read(&file).expect("the film"), body(100_000));

    app.relaunch(film_app);
    assert_eq!(app.read()[0], "Done 100 %");
    app.tap("Remove");
    app.settle();
    assert_eq!(app.read()[0], "Idle 0 %");
    assert!(!file.exists());
}

// As servers that send files do: the rest of one that is the same still.
fn answer_for_the_rest(request: &Request, length: usize) -> Response {
    let headers = &request.headers;
    let value = |name: &str| {
        headers
            .iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value)
    };
    let start = value("Range").and_then(|range| range.strip_prefix("bytes=")?.strip_suffix('-'));
    let start = start.and_then(|start| start.parse::<usize>().ok());
    match (start, value("If-Range").map(String::as_str)) {
        (Some(start), Some("\"7\"")) => {
            let mut rest = answer(length);
            rest.status = 206;
            rest.body.drain(..start);
            let range = format!("bytes {start}-{}/{length}", length - 1);
            rest.headers[0] = ("Content-Range".into(), range);
            rest
        }
        _ => answer(length),
    }
}

fn ranges_asked() -> Vec<String> {
    let asked = take_asked().into_iter();
    let ranges = asked.map(|request| {
        let mut headers = request.headers.into_iter();
        headers
            .find(|(name, _)| name == "Range")
            .map_or("whole".into(), |(_, range)| range)
    });
    ranges.collect()
}

#[test]
fn a_file_goes_on_from_what_is_there_after_the_app_has_ended() {
    respond_after(Duration::from_secs(10), |request| {
        Ok(answer_for_the_rest(request, 100_000))
    });
    let mut app = Headless::launch(film_app);
    app.tap("Start");
    app.advance(6.0);
    assert_eq!(ranges_asked(), ["whole"]);
    app.relaunch(film_app);
    assert!(
        app.read()[0].starts_with("Waiting 6") || app.read()[0].starts_with("Waiting 5"),
        "{:?}",
        app.read()
    );
    app.settle();
    assert_eq!(app.read()[0], "Done 100 %");
    let file = data_directory().join("films/harbor.mp4");
    assert_eq!(fs::read(file).expect("the film"), body(100_000));
    let rest = ranges_asked();
    assert!(
        rest.len() == 1 && rest[0].starts_with("bytes=60"),
        "{rest:?}"
    );
}

#[test]
fn a_file_that_was_stopped_goes_on_when_it_is_started() {
    respond_after(Duration::from_secs(10), |request| {
        Ok(answer_for_the_rest(request, 100_000))
    });
    let mut app = Headless::launch(film_app);
    app.tap("Start");
    app.advance(3.0);
    app.tap("Stop");
    app.advance(30.0);
    let stopped = app.read()[0].clone();
    assert!(
        stopped.starts_with("Stopped 3") || stopped.starts_with("Stopped 2"),
        "{stopped}"
    );
    app.relaunch(film_app);
    assert_eq!(app.read()[0], stopped);
    app.tap("Start");
    app.settle();
    assert_eq!(app.read()[0], "Done 100 %");
    assert_eq!(ranges_asked().len(), 2);
}

#[test]
fn a_file_that_became_another_one_begins_anew() {
    respond_after(Duration::from_secs(10), |_| Ok(answer(50_000)));
    let mut app = Headless::launch(film_app);
    app.tap("Start");
    app.advance(5.0);
    app.tap("Stop");
    respond_with(|_| Ok(answer(70_000)));
    app.tap("Start");
    app.settle();
    let file = data_directory().join("films/harbor.mp4");
    assert_eq!(fs::read(file).expect("the film"), body(70_000));
}

#[test]
fn a_server_that_refuses_is_told_with_its_answer() {
    respond_with(|_| {
        Ok(Response {
            status: 403,
            body: b"not in your country".to_vec(),
            ..Response::default()
        })
    });
    let mut app = Headless::launch(film_app);
    app.tap("Start");
    app.settle();
    assert_eq!(app.read()[0], "Failed(Status(403)) 0 %");
    let answer = film().answer().expect("an answer");
    assert_eq!(answer.body, b"not in your country");
    respond_with(|_| Ok(answer_of_a_film()));
    app.tap("Start");
    app.settle();
    assert_eq!(app.read()[0], "Done 100 %");
}

fn answer_of_a_film() -> Response {
    answer(1_000)
}

#[test]
fn a_file_waits_for_a_network() {
    respond_with(|_| Ok(answer(1_000)));
    let mut app = Headless::launch(film_app);
    app.set_online(false);
    app.tap("Start");
    app.advance(60.0);
    assert_eq!(app.read()[0], "Waiting 0 %");
    app.set_online(true);
    app.advance(5.0);
    app.settle();
    assert_eq!(app.read()[0], "Done 100 %");
}

fn photo_app() -> Result<(), aratu_ui::Error> {
    aratu_ui::run(Config::default(), || {
        let send = || {
            let photo = data_directory().join("boat.jpg");
            fs::write(&photo, body(5_000)).expect("a photo");
            let form = Request::post("https://tide.example/photos", "");
            let form = form.part("title", "Boat").file("photo", "boat.jpg", &photo);
            upload("boat", form).title("Boat").start();
        };
        let sent = || {
            transfers()
                .into_iter()
                .map(|sent| format!("{} {}", sent.name(), told(sent)))
        };
        column()
            .child(button("Send", send))
            .child(text(move || sent().collect::<Vec<_>>().join(", ")))
    })
}

#[test]
fn a_form_with_a_photo_is_sent_although_the_app_ended_and_the_photo_is_gone() {
    respond_after(Duration::from_secs(10), |request| {
        let photo = body(5_000);
        let has_photo = request.body.windows(photo.len()).any(|part| part == photo);
        assert!(has_photo && request.url.ends_with("/photos"));
        Ok(Response {
            status: 201,
            body: b"{\"id\":7}".to_vec(),
            ..Response::default()
        })
    });
    let mut app = Headless::launch(photo_app);
    app.tap("Send");
    app.advance(5.0);
    assert!(app.read()[1].starts_with("boat Going"), "{:?}", app.read());
    fs::remove_file(data_directory().join("boat.jpg")).expect("the photo");
    app.relaunch(photo_app);
    assert!(
        app.read()[1].starts_with("boat Waiting"),
        "{:?}",
        app.read()
    );
    app.settle();
    assert_eq!(app.read()[1], "boat Done 100 %");
    let sent = transfers()[0];
    assert_eq!(sent.answer().expect("an answer").body, b"{\"id\":7}");
    let bytes = sent.bytes();
    app.relaunch(photo_app);
    assert_eq!(
        app.read()[1],
        "boat Done 100 %",
        "until the app has taken note of it"
    );
    assert_eq!(transfers()[0].bytes(), bytes);
    assert!(bytes.done > 5_000, "{bytes:?}");
    transfers()[0].remove();
    app.relaunch(photo_app);
    assert_eq!(app.read(), ["Send"]);
}

#[test]
fn what_was_sent_is_told_as_the_server_answers() {
    respond_with(|_| Ok(Response::default()));
    let mut app = Headless::launch(photo_app);
    app.tap("Send");
    app.settle();
    let bytes = transfers()[0].bytes();
    assert!(
        bytes.done > 5_000 && bytes.whole == Some(bytes.done),
        "{bytes:?}"
    );
}
