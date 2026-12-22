use std::cell::RefCell;
use std::rc::Rc;

use crate::net::{self, Error, Request, Response};
use crate::{
    Element, Headless, ImageSource, column, fetch, image, list, row, show, signal, spawn, text,
};

/// A PNG of one color.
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

/// Notes who is asked, and answers with an image.
fn with_images() -> Rc<RefCell<Vec<String>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let asks = Rc::clone(&asked);
    net::answer_with(move |request| {
        asks.borrow_mut().push(request.url.clone());
        match request.url.ends_with(".png") {
            true => Ok(Response {
                status: 200,
                body: png(64),
                ..Response::default()
            }),
            false => Err(Error::Unreachable),
        }
    });
    asked
}

fn pictures(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    layers.map(|layer| layer.pictures.len()).sum()
}

#[test]
fn what_is_fetched_is_shown_and_so_is_why_it_was_not() {
    net::answer_with(|request| match request.url.as_str() {
        "https://tide.example/today" => Ok(Response {
            status: 200,
            body: b"low at six".to_vec(),
            ..Response::default()
        }),
        _ => Err(Error::TimedOut),
    });
    let said = [signal(String::new()), signal(String::new())];
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        for (said, day) in said.into_iter().zip(["today", "tomorrow"]) {
            spawn(async move {
                let answer = fetch(format!("https://tide.example/{day}")).await;
                said.set(match answer {
                    Ok(answer) => answer.text().unwrap_or_default(),
                    Err(error) => error.to_string(),
                });
            });
        }
        let texts = said.map(|said| text(move || said.get()));
        column().children(texts)
    });
    app.settle();
    assert_eq!(app.read(), ["low at six", "no answer came in time"]);
}

#[test]
fn a_headless_app_with_no_answers_told_reaches_nobody() {
    let said = signal(None);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move { said.set(Some(fetch(Request::get("https://tide.example")).await)) });
        column()
    });
    app.settle();
    assert_eq!(said.get(), Some(Err(Error::Unreachable)));
}

fn photo(at: usize) -> Element {
    image(ImageSource::url(format!("https://tide.example/{at}.png")))
}

#[test]
fn an_image_is_asked_for_once_it_is_near_sight() {
    let asked = with_images();
    let position = signal(0.0);
    let rows = list(100, 100.0, |index| {
        let source = move || ImageSource::url(format!("https://tide.example/{}.png", index.get()));
        row().child(image(source).size(100.0, 100.0))
    });
    let mut app = Headless::new(300.0, 400.0, 1.0, move || rows.fill().position(position));
    wait_for(&mut app, 4);
    let first = asked.borrow().len();
    assert!((4..=8).contains(&first), "{first} asked for");
    assert!(
        asked
            .borrow()
            .contains(&"https://tide.example/0.png".to_owned())
    );

    position.set(5_000.0);
    app.advance(0.1);
    wait_for(&mut app, 4);
    assert!(
        asked
            .borrow()
            .contains(&"https://tide.example/50.png".to_owned())
    );
    assert!(asked.borrow().len() <= first + 10);
}

/// Lets the decoder's threads have time to make so many pictures.
fn wait_for(app: &mut Headless, count: usize) {
    for _ in 0..2_000 {
        app.advance(0.01);
        if pictures(app) >= count {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("{} pictures came, not {count}", pictures(app));
}

#[test]
fn elements_with_one_address_share_the_image_and_a_failure_is_tried_again() {
    let asked = with_images();
    let shown = signal(true);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let lost = move || {
            let lost = ImageSource::url("https://tide.example/lost");
            image(lost).size(20.0, 20.0)
        };
        column()
            .children((0..3).map(|_| photo(1).size(50.0, 50.0)))
            .child(show(move || shown.get(), lost))
    });
    wait_for(&mut app, 3);
    std::thread::sleep(std::time::Duration::from_millis(30));
    app.advance(0.1);
    assert_eq!(pictures(&app), 3, "nothing for the one that is not there");
    for is_shown in [false, true] {
        shown.set(is_shown);
        app.advance(0.1);
    }
    let times = |url: &str| asked.borrow().iter().filter(|asked| *asked == url).count();
    assert_eq!(times("https://tide.example/1.png"), 1);
    assert_eq!(times("https://tide.example/lost"), 2);
}
