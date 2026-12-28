//! Transfers by the network of this computer, with a server of the test that is not always there.

use std::fs;
use std::io::{BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use aratu_ui::net::Request;
use aratu_ui::reply;

use super::*;
use crate::place::Place;
use crate::record::{Asked, Kind, Record};
use crate::test_server::{Head, Server, film, folder, send_film};

const LONGEST: Duration = Duration::from_secs(20);

fn wanted(folder: &Path, name: &str, server: &Server) -> (Store, Record, PathBuf) {
    let file = folder.join(name);
    let request = Request::get(format!("http://{}/{name}", server.address));
    let kind = Kind::Download(Place::Elsewhere(file.clone()));
    let name = format!("{}/{name}", folder.display());
    let mut record = Record::new(name, kind, Asked::of(&request, None));
    (record.is_wanted, record.times_started) = (true, 1);
    (Store::in_folder(folder), record, file)
}

fn start(folder: &Path, name: &str, server: &Server) -> (Store, Start, PathBuf) {
    let (store, record, file) = wanted(folder, name, server);
    store.put(record.clone()).expect("room on the disk");
    begin(store.clone(), &record);
    (store, record.start(), file)
}

fn wait_until(mut what: impl FnMut() -> bool) {
    let began = Instant::now();
    while !what() {
        assert!(began.elapsed() < LONGEST, "nothing came of it");
        thread::sleep(Duration::from_millis(5));
    }
}

fn end_of(store: &Store, start: Start) -> End {
    wait_until(|| {
        store
            .read(start.id)
            .is_some_and(|record| record.end.is_some())
    });
    let record = store.read(start.id).expect("a record");
    record.end.expect("an end")
}

#[test]
fn a_file_is_whole_although_the_connection_breaks_again_and_again() {
    let server = Server::new(|_, head, out| send_film(1_000_000, 300_000, head, out));
    let folder = folder("breaks");
    let (store, start, file) = start(&folder, "film", &server);
    assert!(matches!(end_of(&store, start), End::Answered(answer) if answer.is_ok()));
    assert_eq!(
        fs::read(file).expect("the film"),
        film(1_000_000),
        "each byte once"
    );
    let asked = server.asked();
    assert_eq!(asked, ["", "300000", "600000", "900000"]);
    fs::remove_dir_all(folder).expect("the folder of this test");
}

#[test]
fn a_server_that_is_down_for_a_moment_is_asked_again() {
    let server = Server::new(|number, head, out| match number {
        0 => {}
        1 => {
            let answer = b"HTTP/1.1 503 Busy\r\nRetry-After: 1\r\nContent-Length: 4\r\n\r\nbusy";
            let _ = out.get_mut().write_all(answer);
        }
        _ => send_film(1_000, 1_000, head, out),
    });
    let folder = folder("down");
    let (store, start, file) = start(&folder, "film", &server);
    end_of(&store, start);
    assert_eq!(fs::read(file).expect("the film"), film(1_000));
    fs::remove_dir_all(folder).expect("the folder of this test");
}

#[test]
fn nobody_writes_to_a_file_that_was_let_go() {
    let server = Server::new(|number, head, out| {
        send_film(5_000_000, 2_000_000 + number * 5_000_000, head, out);
        if number == 0 {
            let _ = out.read(&mut [0; 1]);
        }
    });
    let folder = folder("halt");
    let (store, start, file) = start(&folder, "film", &server);
    wait_until(|| store.length_of_part(start.id) >= 1_000_000);
    let (over, mut is_over) = reply();
    halt(start.id, over);
    wait_until(|| {
        let mut nobody = std::task::Context::from_waker(std::task::Waker::noop());
        std::pin::Pin::new(&mut is_over)
            .poll(&mut nobody)
            .is_ready()
    });
    let there = store.length_of_part(start.id);
    thread::sleep(Duration::from_millis(100));
    assert_eq!(store.length_of_part(start.id), there);
    begin(store.clone(), &store.read(start.id).expect("a record"));
    end_of(&store, start);
    assert_eq!(fs::read(file).expect("the film"), film(5_000_000));
    assert_eq!(server.asked(), [String::new(), there.to_string()]);
    fs::remove_dir_all(folder).expect("the folder of this test");
}

#[test]
fn a_few_are_carried_at_a_time() {
    let server = Server::new(|_, head, out| {
        thread::sleep(Duration::from_millis(50));
        send_film(1_000, 1_000, head, out);
    });
    let folder = folder("few");
    let names = ["one", "two", "three", "four", "five", "six", "seven"];
    let started = names.map(|name| start(&folder, name, &server));
    for (store, start, file) in started {
        end_of(&store, start);
        assert_eq!(fs::read(file).expect("the film"), film(1_000));
    }
    let most = server.most_at_once.load(Ordering::SeqCst);
    assert!((1..=AT_ONCE).contains(&most), "{most}");
    fs::remove_dir_all(folder).expect("the folder of this test");
}

#[test]
fn a_photo_is_sent_whole() {
    let server = Server::new(|_, head, out| {
        let mut photo = vec![0; head.length];
        let is_whole = out.read_exact(&mut photo).is_ok() && photo == film(700_000);
        assert!(is_whole && head.line.starts_with("POST /boats"));
        let answer = b"HTTP/1.1 201 Made\r\nContent-Length: 8\r\n\r\n{\"id\":7}";
        let _ = out.get_mut().write_all(answer);
    });
    let folder = folder("photo");
    let photo = folder.join("boat.jpg");
    fs::write(&photo, film(700_000)).expect("a photo");
    let request = Request::post(format!("http://{}/boats", server.address), "");
    let asked = Asked::of(&request, Some(Place::Elsewhere(photo.clone())));
    let mut record = Record::new("a photo that is sent".into(), Kind::Upload, asked);
    (record.is_wanted, record.times_started) = (true, 1);
    let (store, start) = (Store::in_folder(&folder), record.start());
    store.put(record.clone()).expect("room on the disk");
    begin(store.clone(), &record);
    assert!(matches!(end_of(&store, start), End::Answered(answer) if answer.status == 201));
    wait_until(|| store.body_of_answer(start.id) == b"{\"id\":7}");
    assert!(photo.exists(), "it is of the app");
    fs::remove_dir_all(folder).expect("the folder of this test");
}

// The server waits in the middle of the first answer until nobody listens any more.
fn slow_film(number: usize, head: &Head, out: &mut BufReader<TcpStream>) {
    let most = if number == 0 { 1_000_000 } else { 2_000_000 };
    send_film(2_000_000, most, head, out);
    if number == 0 {
        let _ = out.read(&mut [0; 1]);
    }
}

#[test]
fn a_job_goes_on_until_all_that_has_a_title_is_over() {
    let server = Server::new(|_, head, out| {
        send_film(2_000, 1_000, head, out);
        thread::sleep(Duration::from_millis(100));
    });
    let folder = folder("titles");
    let mut terms = None;
    for (number, name) in [(1, "Harbor"), (2, "Lagoon")] {
        let (store, mut record, _) = wanted(&folder, name, &server);
        (record.number, record.title) = (number, Some(name.into()));
        store.put(record.clone()).expect("room on the disk");
        terms = Some(record.terms());
    }
    let (store, terms) = (Store::in_folder(&folder), terms.expect("two of them"));
    let first = jobs::attend(&store, terms).expect("two of them");
    assert_eq!(
        (first.title.as_str(), first.thousandths),
        ("Harbor +1", None)
    );
    assert!(jobs::is_attended(terms));
    let mut told = Vec::new();
    while let Some(word) = jobs::attend(&store, terms) {
        told.push(word.thousandths);
    }
    assert!(!jobs::is_attended(terms));
    assert!(told.iter().flatten().all(|told| *told <= 1_000), "{told:?}");
    assert!(folder.join("Harbor").exists() && folder.join("Lagoon").exists());
    fs::remove_dir_all(folder).expect("the folder of this test");
}

#[test]
fn one_that_may_cost_nothing_goes_on_while_its_job_does() {
    let server = Server::new(slow_film);
    let folder = folder("free");
    let (store, mut record, file) = wanted(&folder, "film", &server);
    record.is_unmetered = true;
    store.put(record.clone()).expect("room on the disk");
    let (start, terms) = (record.start(), record.terms());
    assert!(
        !jobs::begin_with_a_job(store.clone(), &record),
        "no job yet"
    );
    thread::sleep(Duration::from_millis(50));
    assert_eq!(server.asked(), [""; 0]);

    assert!(jobs::attend(&store, terms).is_some());
    wait_until(|| store.length_of_part(start.id) >= 500_000);
    jobs::leave(terms, false);
    wait_until(|| lock().load(start.id).is_none());
    let there = store.length_of_part(start.id);
    assert!(store.under_way(start).is_some(), "it is wanted still");

    assert!(jobs::attend(&store, terms).is_some());
    end_of(&store, start);
    assert_eq!(fs::read(file).expect("the film"), film(2_000_000));
    assert_eq!(server.asked(), [String::new(), there.to_string()]);
    wait_until(|| jobs::attend(&store, terms).is_none());
    fs::remove_dir_all(folder).expect("the folder of this test");
}

#[test]
fn what_is_stopped_where_the_system_shows_it_stays_so() {
    let server = Server::new(slow_film);
    let folder = folder("stopped");
    let (store, mut record, _) = wanted(&folder, "film", &server);
    (record.is_unmetered, record.title) = (true, Some("Harbor".into()));
    store.put(record.clone()).expect("room on the disk");
    let (start, terms) = (record.start(), record.terms());
    assert!(jobs::attend(&store, terms).is_some());
    wait_until(|| store.length_of_part(start.id) >= 500_000);
    jobs::stop(&store, terms);
    wait_until(|| jobs::attend(&store, terms).is_none());
    assert!(store.under_way(start).is_none());
    assert!(store.length_of_part(start.id) >= 500_000, "to go on from");
    fs::remove_dir_all(folder).expect("the folder of this test");
}
