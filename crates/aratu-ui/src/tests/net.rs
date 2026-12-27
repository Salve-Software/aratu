use std::cell::RefCell;
#[cfg(target_vendor = "apple")]
use std::io::{Read, Write};
#[cfg(target_vendor = "apple")]
use std::net::TcpListener;
use std::rc::Rc;
#[cfg(target_vendor = "apple")]
use std::time::Duration;

use aratu_image::encode_png;

use crate::net::{self, Error, Request, Response};
use crate::{
    Element, Headless, Image, ImageSource, column, fetch, image, list, preload_image, row, show,
    signal, spawn, text,
};

fn png(side: u32) -> Vec<u8> {
    let texels = vec![200; (side * side * 4) as usize];
    encode_png(&Image::new(side, side, texels).expect("its texels"))
}

fn with_images() -> Rc<RefCell<Vec<String>>> {
    let requested = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&requested);
    net::respond_with(move |request| {
        log.borrow_mut().push(request.url.clone());
        if request.url.ends_with("missing") {
            return Err(Error::Unreachable);
        }
        Ok(Response {
            status: 200,
            body: png(64),
            ..Response::default()
        })
    });
    requested
}

fn pictures(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    layers.map(|layer| layer.pictures.len()).sum()
}

#[test]
fn a_fetched_text_or_its_error_is_shown() {
    net::respond_with(|request| match request.url.as_str() {
        "https://tide.example/today" => Ok(Response {
            status: 200,
            body: b"low at six".to_vec(),
            ..Response::default()
        }),
        _ => Err(Error::TimedOut),
    });
    let labels = [signal(String::new()), signal(String::new())];
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        for (label, day) in labels.into_iter().zip(["today", "tomorrow"]) {
            spawn(async move {
                let result = fetch(format!("https://tide.example/{day}")).await;
                label.set(match result {
                    Ok(response) => response.text().unwrap_or_default(),
                    Err(error) => error.to_string(),
                });
            });
        }
        column().children(labels.map(|label| text(move || label.get())))
    });
    app.settle();
    assert_eq!(app.read(), ["low at six", "the request timed out"]);
}

#[test]
fn an_answer_takes_some_time_as_that_of_a_server_does() {
    let shown = signal("Loading".to_owned());
    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&asked);
    net::respond_with(move |request| {
        log.borrow_mut().push(request.url.clone());
        Ok(Response {
            status: 200,
            body: b"low at six".to_vec(),
            ..Response::default()
        })
    });
    let is_open = signal(true);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let ask = move |url: &'static str| async move {
            if let Ok(response) = fetch(url).await {
                shown.set(response.text().unwrap_or_default());
            }
        };
        spawn(ask("https://tide.example/today"));
        let left_soon = show(is_open, move || {
            spawn(ask("https://tide.example/left"));
            text("A screen")
        });
        column().child(text(shown)).child(left_soon)
    });
    assert_eq!(app.read(), ["Loading", "A screen"]);
    is_open.set(false);
    app.advance(0.01);
    assert_eq!(app.read(), ["low at six"]);
    assert_eq!(
        *asked.borrow(),
        ["https://tide.example/today"],
        "the other was given up"
    );
}

pub(super) fn answer<T: 'static>(ask: impl Future<Output = T> + 'static) -> T {
    let answer = Rc::new(RefCell::new(None));
    let place = Rc::clone(&answer);
    let ask = RefCell::new(Some(ask));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        if let Some(ask) = ask.take() {
            let place = Rc::clone(&place);
            spawn(async move {
                place.replace(Some(ask.await));
            });
        }
        column()
    });
    app.settle();
    drop(app);
    answer.take().expect("an answer")
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_headless_app_reaches_a_server_once_it_may() {
    let server = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let url = format!("http://{}/today", server.local_addr().expect("its address"));
    let ask = || {
        let url = url.clone();
        answer(async move { fetch(url).await })
    };
    assert_eq!(ask(), Err(Error::Unreachable));

    let served = std::thread::spawn(move || {
        let (mut client, _) = server.accept().expect("a client");
        let first = client.read(&mut [0; 1_024]).expect("a request");
        std::thread::sleep(Duration::from_millis(20));
        let head = "HTTP/1.1 200 OK
Content-Length: 10

";
        write!(client, "{head}low at six").expect("the client is there");
        first
    });
    net::reach_servers();
    let response = ask().expect("a response");
    assert_eq!((response.status, &*response.url), (200, &*url));
    assert_eq!(response.text().as_deref(), Ok("low at six"));
    assert!(served.join().expect("the server") > 0);
}

fn respond_with_text(text: &'static str) {
    net::respond_with(move |_| {
        Ok(Response {
            status: 200,
            body: text.into(),
            ..Response::default()
        })
    });
}

#[test]
fn a_value_is_sent_and_read_as_json() {
    net::respond_with(|request| {
        Ok(Response {
            status: 201,
            body: request.body.clone(),
            ..Response::default()
        })
    });
    let note = answer(async {
        let request = Request::post("https://tide.example/notes", "").json(&("low", 6))?;
        fetch(request).await?.json::<(String, u8)>()
    });
    assert_eq!(note, Ok(("low".into(), 6)));
}

#[test]
fn a_body_is_read_line_by_line() {
    respond_with_text("low at six\r\n\nhigh at noon\nlow");
    let lines = answer(async {
        let mut response = fetch("https://tide.example/today").stream().await?;
        assert!(response.is_ok());
        let mut lines = Vec::new();
        while let Some(line) = response.line().await? {
            lines.push(line);
        }
        Ok::<_, Error>(lines)
    });
    let expected = ["low at six", "", "high at noon", "low"].map(String::from);
    assert_eq!(lines, Ok(expected.to_vec()));
}

#[test]
fn bytes_after_a_line_are_not_lost() {
    respond_with_text("two\nlow at six");
    let rest = answer(async {
        let mut response = fetch("https://tide.example/today").stream().await?;
        assert_eq!(response.line().await?.as_deref(), Some("two"));
        let rest = response.chunk().await?;
        assert_eq!(response.chunk().await?, None);
        Ok::<_, Error>(rest)
    });
    assert_eq!(rest, Ok(Some(b"low at six".to_vec())));
}

#[test]
fn a_download_goes_to_a_file() {
    respond_with_text("low at six");
    let file = std::env::temp_dir().join(format!("aratu-download-{}", std::process::id()));
    let target = file.clone();
    let response = answer(async { fetch("https://tide.example/today").save_to(target).await });
    assert_eq!(response.map(|response| response.body), Ok(Vec::new()));
    assert_eq!(std::fs::read(&file).expect("the file"), b"low at six");
    std::fs::remove_file(file).expect("the file");
}

#[test]
fn servers_are_unreachable_for_a_headless_app() {
    let result = signal(None);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move { result.set(Some(fetch(Request::get("https://tide.example")).await)) });
        column()
    });
    app.settle();
    assert_eq!(result.get(), Some(Err(Error::Unreachable)));
}

fn photo(at: usize) -> Element {
    image(ImageSource::url(format!("https://tide.example/{at}.png")))
}

#[test]
fn an_image_is_requested_once_it_is_near_the_viewport() {
    let requested = with_images();
    let position = signal(0.0);
    let rows = list(100, 100.0, |index| {
        let source = move || ImageSource::url(format!("https://tide.example/{}.png", index.get()));
        row().child(image(source).size(100.0, 100.0))
    });
    let mut app = Headless::new(300.0, 400.0, 1.0, move || rows.fill().position(position));
    wait_for(&mut app, 4);
    let first = requested.borrow().len();
    assert!((4..=8).contains(&first), "{first} requested");
    assert!(
        requested
            .borrow()
            .contains(&"https://tide.example/0.png".to_owned())
    );

    position.set(5_000.0);
    app.advance(0.1);
    wait_for(&mut app, 4);
    assert!(
        requested
            .borrow()
            .contains(&"https://tide.example/50.png".to_owned())
    );
    assert!(requested.borrow().len() <= first + 10);
}

#[test]
fn a_test_that_settles_has_the_images_of_its_server() {
    let _requested = with_images();
    let mut app = Headless::new(300.0, 400.0, 1.0, || {
        column().children((0..4).map(|at| photo(at).size(50.0, 50.0)))
    });
    app.settle();
    assert_eq!(pictures(&app), 4);
}

#[test]
fn an_image_that_was_loaded_ahead_is_there_in_the_first_frame() {
    let requested = with_images();
    let is_next = signal(false);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        column().child(show(is_next, || photo(1).size(50.0, 50.0)))
    });
    for _ in 0..2 {
        preload_image(ImageSource::url("https://tide.example/1.png"), [50.0, 50.0]);
    }
    app.settle();
    assert_eq!((pictures(&app), requested.borrow().len()), (0, 1));
    is_next.set(true);
    app.advance(0.001);
    assert_eq!((pictures(&app), requested.borrow().len()), (1, 1));
}

#[test]
fn an_image_that_is_shown_while_it_is_loaded_ahead_is_asked_for_once() {
    let requested = with_images();
    let mut app = Headless::new(300.0, 400.0, 1.0, || {
        preload_image(ImageSource::url("https://tide.example/1.png"), [50.0, 50.0]);
        column().child(photo(1).size(50.0, 50.0))
    });
    app.settle();
    assert_eq!((pictures(&app), requested.borrow().len()), (1, 1));
}

#[test]
fn an_image_that_could_not_be_loaded_ahead_is_asked_for_when_it_is_shown() {
    let requested = with_images();
    let is_next = signal(false);
    let missing = || ImageSource::url("https://tide.example/missing");
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        column().child(show(is_next, move || image(missing()).size(50.0, 50.0)))
    });
    preload_image(missing(), [50.0, 50.0]);
    app.settle();
    is_next.set(true);
    app.settle();
    assert_eq!((pictures(&app), requested.borrow().len()), (0, 2));
}

fn wait_for(app: &mut Headless, count: usize) {
    for _ in 0..2_000 {
        app.advance(0.01);
        if pictures(app) >= count {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("{} pictures instead of {count}", pictures(app));
}

#[test]
fn elements_with_the_same_url_share_the_image_and_a_failure_is_retried() {
    let requested = with_images();
    let shown = signal(true);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let missing =
            move || image(ImageSource::url("https://tide.example/missing")).size(20.0, 20.0);
        column()
            .children((0..3).map(|_| photo(1).size(50.0, 50.0)))
            .child(show(move || shown.get(), missing))
    });
    wait_for(&mut app, 3);
    std::thread::sleep(std::time::Duration::from_millis(30));
    app.advance(0.1);
    assert_eq!(pictures(&app), 3, "nothing for the missing one");
    for is_shown in [false, true] {
        shown.set(is_shown);
        app.advance(0.1);
    }
    let count = |url: &str| requested.borrow().iter().filter(|it| *it == url).count();
    assert_eq!(count("https://tide.example/1.png"), 1);
    assert_eq!(count("https://tide.example/missing"), 2);
}
