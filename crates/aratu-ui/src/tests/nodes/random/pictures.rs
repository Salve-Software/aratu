//! What the pictures of a tree show: pixels, a file that is decoded in a thread of its own, one that is
//! no image, and what is drawn on a canvas.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use aratu_image::encode_png;
use aratu_scene::{Image, Rect};

use super::plan::{COLORS, WORDS};
use crate::canvas::{Path, canvas};
use crate::{Element, ImageSource, ImageState, Signal, signal};

pub(super) const SOURCES: usize = 5;

thread_local! {
    static SQUARE: Image = solid([4, 4], 200);
    static WIDE: Image = solid([40, 20], 220);
    static STATES: RefCell<HashMap<u32, Signal<ImageState>>> = RefCell::default();
}

fn solid([width, height]: [u32; 2], level: u8) -> Image {
    let texels = vec![level; (width * height * 4) as usize];
    Image::new(width, height, texels).expect("a valid size")
}

fn file(at: usize) -> ImageSource {
    static FILES: OnceLock<[Arc<[u8]>; 2]> = OnceLock::new();
    let files = FILES.get_or_init(|| {
        let encoded = |size, level| Arc::from(encode_png(&solid(size, level)));
        [encoded([64, 48], 230), encoded([30, 90], 250)]
    });
    ImageSource::Bytes(Arc::clone(&files[at]))
}

pub(super) fn source(at: usize) -> ImageSource {
    match at {
        0 => ImageSource::Pixels(SQUARE.with(Image::clone)),
        1 => ImageSource::Pixels(WIDE.with(Image::clone)),
        2 | 3 => file(at - 2),
        _ => ImageSource::Static(b"no image"),
    }
}

pub(super) fn told_state(id: u32) -> Signal<ImageState> {
    let state = signal(ImageState::Loading);
    STATES.with_borrow_mut(|states| states.insert(id, state));
    state
}

pub(super) fn state_of(id: u32) -> Option<ImageState> {
    let told = STATES.with_borrow(|states| states.get(&id).copied());
    let told = told.filter(|state| state.is_alive());
    told.map(Signal::get_untracked)
}

pub(super) fn drawing(words: usize, ink: usize) -> Element {
    canvas(move |canvas| {
        let [width, height] = canvas.size();
        let all = Rect::new(0.0, 0.0, width, height / 2.0);
        canvas.fill(&Path::rect(all), COLORS[ink]);
        canvas.text(WORDS[words], [2.0, height], 9.0, COLORS[ink]);
    })
}
