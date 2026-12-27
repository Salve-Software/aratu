//! Photos and other files on their way to a server.

use std::fs;
use std::path::PathBuf;

use super::net::answer;
use crate::net::{self, Error, Request, Response};
use crate::{Headless, fetch};

const ALBUM: &str = "https://tide.example/album";

fn photo() -> PathBuf {
    let folder = Headless::directory();
    fs::create_dir_all(&folder).expect("the disk of the phone");
    let photo = folder.join("boat.jpg");
    fs::write(&photo, [7; 1_000]).expect("a file");
    photo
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
