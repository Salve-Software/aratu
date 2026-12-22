use std::cell::RefCell;
use std::rc::Rc;

use crate::net::{self, Error, Request, Response};
use crate::{
    Element, Headless, ImageSource, column, fetch, image, list, row, show, signal, spawn, text,
};

fn png(side: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, side, side);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("a header");
    let texels = vec![200; (side * side * 4) as usize];
    writer.write_image_data(&texels).expect("its texels");
    drop(writer);
    bytes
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
