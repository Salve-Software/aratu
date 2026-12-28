use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use super::png;
use crate::net::{self, Error, Response};
use crate::{
    Element, Headless, ImageSource, ImageState, Signal, batch, column, image, row, scroll, show,
    signal, text,
};

const TIDE: &str = "https://tide.example/low.png";

struct Server {
    is_up: Signal<bool>,
    requested: Rc<RefCell<Vec<String>>>,
}

impl Server {
    fn new() -> Self {
        let is_up = signal(true);
        let requested = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&requested);
        net::respond_with(move |request| {
            log.borrow_mut().push(request.url.clone());
            if !is_up.get_untracked() {
                return Err(Error::Unreachable);
            }
            Ok(Response {
                status: 200,
                body: png(64, 64).to_vec(),
                ..Response::default()
            })
        });
        Self { is_up, requested }
    }

    fn requests(&self) -> usize {
        self.requested.borrow().len()
    }
}

fn photo(state: Signal<ImageState>) -> Element {
    image(ImageSource::url(TIDE))
        .size(50.0, 50.0)
        .image_state(state)
}

#[test]
fn an_image_is_loading_until_it_is_shown() {
    let _server = Server::new();
    let state = signal(ImageState::default());
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let waits = show(move || state.get() == ImageState::Loading, || text("…"));
        column().child(photo(state).child(waits))
    });
    assert_eq!(
        (state.get(), app.read()),
        (ImageState::Loading, vec!["…".into()])
    );
    app.settle();
    assert_eq!(state.get(), ImageState::Shown);
    assert!(app.read().is_empty());
}

#[test]
fn an_image_that_failed_can_be_asked_for_again() {
    let server = Server::new();
    server.is_up.set(false);
    let [state, other] = [(); 2].map(|()| signal(ImageState::Loading));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        column().child(photo(state)).child(photo(other))
    });
    app.settle();
    assert_eq!([state.get(), other.get()], [ImageState::Failed; 2]);
    server.is_up.set(true);
    app.settle();
    assert_eq!((state.get(), server.requests()), (ImageState::Failed, 1));
    state.set(ImageState::Loading);
    app.settle();
    assert_eq!([state.get(), other.get()], [ImageState::Shown; 2]);
    assert_eq!(server.requests(), 2);
}

#[test]
fn an_image_that_fails_again_says_so_again() {
    let server = Server::new();
    server.is_up.set(false);
    let state = signal(ImageState::Loading);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || column().child(photo(state)));
    for requests in 1..=3 {
        app.settle();
        assert_eq!(
            (state.get(), server.requests()),
            (ImageState::Failed, requests)
        );
        state.set(ImageState::Loading);
    }
}

#[test]
fn another_image_in_its_place_is_loading_again() {
    let _server = Server::new();
    let (state, at) = (signal(ImageState::Loading), signal(0));
    let told = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&told);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        crate::effect(move || log.borrow_mut().push(state.get()));
        let source = move || ImageSource::url(format!("https://tide.example/{}.png", at.get()));
        column().child(image(source).size(50.0, 50.0).image_state(state))
    });
    app.settle();
    at.set(1);
    app.settle();
    let expected = [ImageState::Loading, ImageState::Shown].repeat(2);
    assert_eq!(*told.borrow(), expected);
}

#[test]
fn an_image_asked_for_in_the_place_of_another_is_shown_only_there() {
    let server = Server::new();
    server.is_up.set(false);
    let ([state, other], url) = ([(); 2].map(|()| signal(ImageState::Loading)), signal(TIDE));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let changes = image(move || ImageSource::url(url.get())).size(50.0, 50.0);
        column()
            .child(changes.image_state(state))
            .child(photo(other))
    });
    app.settle();
    server.is_up.set(true);
    batch(|| {
        url.set("https://tide.example/high.png");
        state.set(ImageState::Loading);
    });
    app.settle();
    assert_eq!(
        [state.get(), other.get()],
        [ImageState::Shown, ImageState::Failed]
    );
    assert_eq!(server.requests(), 2);
}

#[test]
fn an_image_that_grows_is_shown_all_the_time() {
    let _server = Server::new();
    let (state, side) = (signal(ImageState::Loading), signal(20.0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let picture = image(ImageSource::url(TIDE)).image_state(state);
        column().child(picture.width(side).height(side))
    });
    app.settle();
    let changes = Rc::new(RefCell::new(0));
    let count = Rc::clone(&changes);
    crate::effect(move || {
        state.get();
        *count.borrow_mut() += 1;
    });
    side.set(200.0);
    app.settle();
    assert_eq!((state.get(), *changes.borrow()), (ImageState::Shown, 1));
}

#[test]
fn an_image_out_of_sight_is_not_asked_for() {
    let server = Server::new();
    let (state, position) = (signal(ImageState::Loading), signal(0.0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let content = column().child(row().height(5_000.0)).child(photo(state));
        scroll().fill().position(position).child(content)
    });
    app.settle();
    assert_eq!((state.get(), server.requests()), (ImageState::Loading, 0));
    position.set(5_000.0);
    app.settle();
    assert_eq!((state.get(), server.requests()), (ImageState::Shown, 1));
    position.set(0.0);
    app.settle();
    assert_eq!(
        state.get(),
        ImageState::Shown,
        "it is not told to have left"
    );
}

#[test]
fn an_image_that_is_kept_loaded_is_there_before_it_is_seen() {
    let server = Server::new();
    let state = signal(ImageState::Loading);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let below = photo(state).keep_loaded();
        let content = column().child(row().height(5_000.0)).child(below);
        scroll().fill().child(content)
    });
    app.settle();
    assert_eq!((state.get(), server.requests()), (ImageState::Shown, 1));
}

#[test]
fn a_file_that_is_no_image_has_failed() {
    let state = signal(ImageState::Loading);
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        column().child(image(b"no image").size(50.0, 50.0).image_state(state))
    });
    app.settle();
    assert_eq!(state.get(), ImageState::Failed);
}

#[test]
fn an_image_hidden_since_it_failed_is_asked_for_once_it_is_another() {
    let server = Server::new();
    let (state, at) = (signal(ImageState::Loading), signal(0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let source = move || match at.get() {
            0 => ImageSource::Static(b"no image"),
            _ => ImageSource::url(TIDE),
        };
        let photo = image(source).size(50.0, 50.0).image_state(state);
        column().child(photo.hidden(move || state.get() == ImageState::Failed))
    });
    app.settle();
    assert_eq!((state.get(), server.requests()), (ImageState::Failed, 0));
    at.set(1);
    app.settle();
    assert_eq!((state.get(), server.requests()), (ImageState::Shown, 1));
}

#[test]
fn all_sizes_of_an_address_are_one_request() {
    let asked = Rc::new(RefCell::new(0));
    let count = Rc::clone(&asked);
    net::respond_after(Duration::from_millis(100), move |_| {
        *count.borrow_mut() += 1;
        Ok(Response {
            status: 200,
            body: png(400, 400).to_vec(),
            ..Response::default()
        })
    });
    let ([small, large], side) = ([(); 2].map(|()| signal(ImageState::Loading)), signal(20.0));
    let mut app = Headless::new(300.0, 400.0, 1.0, move || {
        let photo = |state| image(ImageSource::url(TIDE)).image_state(state);
        column()
            .child(photo(small).width(side).height(side))
            .child(photo(large).size(200.0, 200.0))
    });
    app.advance(0.05);
    side.set(60.0);
    app.settle();
    assert_eq!([small.get(), large.get()], [ImageState::Shown; 2]);
    assert_eq!(*asked.borrow(), 1);
}
