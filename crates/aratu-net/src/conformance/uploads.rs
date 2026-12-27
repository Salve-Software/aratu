use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use super::requests::fetch;
use super::server::{SLOW_UPLOAD, Server};
use crate::{Request, Sender};

const HALF_OF_A_SLOW_UPLOAD: Duration = Duration::from_millis(700);

struct TemporaryFile(PathBuf);

impl TemporaryFile {
    fn new(name: &str, length: usize) -> (Self, Vec<u8>) {
        let name = format!("aratu-net-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let content: Vec<u8> = (0..length).map(|at| (at % 251) as u8).collect();
        fs::write(&path, &content).expect("a file");
        (Self(path), content)
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _it_may_be_gone = fs::remove_file(&self.0);
    }
}

pub fn a_form_has_its_files_as_they_are_on_the_disk(send: Sender) {
    let server = Server::new();
    let (file, content) = TemporaryFile::new("form", 3 << 20);
    let request = Request::post(server.url("/echo"), "")
        .part("title", "Low tide")
        .file("photo", "boat.jpg", &file.0)
        .file("note", "note.txt", "six");
    let whole = request.clone().with_whole_body().expect("the file").body;
    assert!(whole.len() > content.len());
    let response = fetch(send, request).expect("a response");
    assert!(response.body == whole, "{} bytes", response.body.len());
}

pub fn a_file_is_sent_again_after_a_redirect(send: Sender) {
    let server = Server::new();
    let (file, content) = TemporaryFile::new("redirect", 300_000);
    let request = Request::post(server.url("/moved/as-it-is"), &file.0)
        .header("Content-Type", "application/octet-stream");
    fetch(send, request).expect("a response");
    let received = server.received();
    let last = received.last().expect("a request");
    assert_eq!(last.path(), "/hello");
    assert!(last.body == content, "{} bytes", last.body.len());
}

pub fn a_file_that_is_not_there_is_an_error(send: Sender) {
    let server = Server::new();
    let missing = PathBuf::from("/nowhere/boat.jpg");
    let result = fetch(send, Request::post(server.url("/echo"), missing));
    let error = result.expect_err("there is nothing to send").to_string();
    assert!(error.contains("cannot read /nowhere/boat.jpg"), "{error}");
    assert_eq!(server.received().len(), 0);
}

pub fn a_file_written_anew_halfway_is_sent_as_it_was_or_is_an_error(send: Sender) {
    let server = Server::new();
    let (file, content) = TemporaryFile::new("anew", SLOW_UPLOAD);
    let path = file.0.clone();
    let writer = thread::spawn(move || {
        thread::sleep(HALF_OF_A_SLOW_UPLOAD);
        fs::write(path, "low at six").expect("the file");
    });
    match fetch(send, Request::post(server.url("/slowly"), &file.0)) {
        Ok(_) => assert!(server.received()[0].body == content),
        Err(error) => assert!(error.to_string().contains("cannot read"), "{error}"),
    }
    writer.join().expect("the file");
}
