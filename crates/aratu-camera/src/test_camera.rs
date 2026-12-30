//! The camera of a test, which takes the photos that the test has.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use aratu_system::copy_photo;
use aratu_ui::{ReplySender, Signal, on_cleanup, on_test_phone, spawn, untrack};

use crate::{Error, Facing, permission, request_permission};

type Taker = Rc<dyn Fn() -> Option<PathBuf>>;

#[derive(Default)]
struct OnScreen(Vec<Signal<Facing>>);

thread_local! {
    static TAKER: RefCell<Option<Taker>> = const { RefCell::new(None) };
}

/// Takes the photos of a headless app, for tests: returns a file, of which the app gets a copy, or `None`
/// for a user who leaves the camera. Without it there is no photo.
pub fn take_photos_with(take: impl Fn() -> Option<PathBuf> + 'static) {
    TAKER.set(Some(Rc::new(take)));
}

fn take() -> Option<PathBuf> {
    let taker = TAKER.with_borrow(Clone::clone)?;
    taker().map(|photo| copy_photo(&photo))
}

pub(crate) fn open_camera(photo: ReplySender<Option<PathBuf>>) {
    spawn(async move {
        let is_allowed = request_permission().await.is_granted();
        photo.send(is_allowed.then(take).flatten());
    });
}

pub(crate) fn show(camera: Signal<Facing>) {
    on_test_phone(|OnScreen(cameras)| cameras.push(camera));
    on_cleanup(move || on_test_phone(|OnScreen(cameras)| cameras.retain(|it| *it != camera)));
}

pub(crate) fn is_open(camera: Signal<Facing>) -> bool {
    let is_on_screen = on_test_phone(|OnScreen(cameras)| cameras.contains(&camera));
    is_on_screen && untrack(permission).is_granted()
}

pub(crate) fn take_photo(camera: Signal<Facing>) -> Result<PathBuf, Error> {
    if !is_open(camera) {
        return Err(Error::Closed);
    }
    take().ok_or(Error::Failed)
}
