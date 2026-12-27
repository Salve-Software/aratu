//! Photos and other files on their way to a server.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use super::net::answer;
use crate::net::{self, Error, Method, Request, Response};
use crate::{Headless, Signal, column, fetch, signal, spawn};

const ALBUM: &str = "https://tide.example/album";

fn photo() -> PathBuf {
    let folder = Headless::directory();
    fs::create_dir_all(&folder).expect("the disk of the phone");
    let photo = folder.join("boat.jpg");
    fs::write(&photo, [7; 1_000]).expect("a file");
    photo
}

fn upload(method: Method, sent: Signal<f32>, result: Signal<Option<bool>>) -> Headless {
    Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move {
            let request = Request::new(method, ALBUM).file("photo", "boat.jpg", photo());
            let fetch = fetch(request).wait_for_network().upload_progress(sent);
            result.set(Some(fetch.await.is_ok_and(|response| response.is_ok())));
        });
        column()
    })
}

fn created() -> Response {
    Response {
        status: 201,
        ..Response::default()
    }
}

#[test]
fn a_signal_follows_a_photo_on_its_way() {
    net::respond_after(Duration::from_secs(4), |_| Ok(created()));
    let (sent, result) = (signal(0.0), signal(None));
    let mut app = upload(Method::Post, sent, result);
    for part in [0.25, 0.5, 0.75] {
        app.advance(1.0);
        assert!((sent.get() - part).abs() < 0.01, "{} at {part}", sent.get());
    }
    assert_eq!(result.get(), None);
    app.settle();
    assert_eq!((sent.get(), result.get()), (1.0, Some(true)));
}

#[test]
fn a_photo_that_is_sent_again_begins_anew() {
    net::respond_after(Duration::from_secs(4), |_| Ok(created()));
    let (sent, result) = (signal(0.0), signal(None));
    let mut app = upload(Method::Put, sent, result);
    app.advance(3.0);
    app.set_online(false);
    app.advance(5.0);
    assert!((sent.get() - 0.75).abs() < 0.01, "it waits: {}", sent.get());
    app.set_online(true);
    app.advance(1.0);
    assert!((sent.get() - 0.25).abs() < 0.01, "{}", sent.get());
    app.settle();
    assert_eq!((sent.get(), result.get()), (1.0, Some(true)));
}

#[test]
fn the_server_of_a_test_gets_the_file_and_not_its_path() {
    net::respond_with(|request| {
        let has_photo = request.body.windows(1_000).any(|part| part == [7; 1_000]);
        let is_named = String::from_utf8_lossy(&request.body).contains("filename=\"boat.jpg\"");
        Ok(Response {
            status: if has_photo && is_named { 200 } else { 400 },
            ..Response::default()
        })
    });
    let sent = answer(async {
        let request = Request::post(ALBUM, "").file("photo", "boat.jpg", photo());
        fetch(request).await?.ok()
    });
    assert!(sent.is_ok(), "{sent:?}");
}

#[test]
fn a_file_that_is_gone_is_an_error_with_its_name() {
    net::respond_with(|_| panic!("there is nothing to send"));
    let missing = PathBuf::from("/nowhere/boat.jpg");
    let sent = answer(async { fetch(Request::post(ALBUM, missing)).await });
    let Err(Error::Other(reason)) = sent else {
        panic!("{sent:?}");
    };
    assert!(reason.contains("cannot read /nowhere/boat.jpg"), "{reason}");
}

#[test]
fn a_request_that_sends_nothing_has_no_progress() {
    net::respond_after(Duration::from_secs(2), |_| Ok(created()));
    let sent = signal(0.0);
    let result = answer(async move {
        let answer = fetch(ALBUM).upload_progress(sent).await;
        (answer.is_ok(), sent.get_untracked())
    });
    assert_eq!(result, (true, 0.0));
}
