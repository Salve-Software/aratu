//! What a frame had to make. Only a build for development counts it.

use std::cell::RefCell;
use std::fmt;
use std::panic::Location;

use aratu_reactive::take_runs;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::Headless;
use crate::element::source::Source;

type Place = &'static Location<'static>;

const IS_DEVELOPMENT: bool = cfg!(debug_assertions);
const MOST_AT_ONCE: u32 = 1_000;
const PLACES_TOLD: usize = 3;

/// What a frame had to make for the screen: the same in each run and on each computer, which its time
/// is not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameWork {
    /// The elements that were described.
    pub elements: u32,
    /// The texts that were laid out: new ones, and those that changed.
    pub texts: u32,
    /// The closures, effects and memos that ran, for the first time or as a signal changed.
    pub closures: u32,
    made_at: FxHashMap<Place, u32>,
}

#[derive(Default)]
struct Frames {
    now: FrameWork,
    heaviest: FrameWork,
    told: FxHashSet<Place>,
}

thread_local! {
    static FRAMES: RefCell<Frames> = RefCell::default();
}

impl FrameWork {
    // About the instructions that each took in a list of cards on an M4, in thousands.
    fn weight(&self) -> u64 {
        u64::from(self.elements) * 3 + u64::from(self.texts) * 4 + u64::from(self.closures)
    }

    fn places(&self) -> Vec<(Place, u32)> {
        let mut places: Vec<(Place, u32)> = self.made_at.iter().map(|(at, n)| (*at, *n)).collect();
        places.sort_unstable_by_key(|(place, count)| {
            (u32::MAX - count, place.file(), place.line(), place.column())
        });
        places
    }
}

impl fmt::Display for FrameWork {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            elements,
            texts,
            closures,
            ..
        } = self;
        write!(
            out,
            "{elements} elements, {texts} texts, {closures} closures"
        )?;
        for (at, (place, count)) in self.places().iter().take(PLACES_TOLD).enumerate() {
            let start = if at == 0 {
                "; elements were made at"
            } else {
                ","
            };
            write!(out, "{start} {place} ({count})")?;
        }
        Ok(())
    }
}

impl Headless {
    /// Returns what the frame with the most to do since the last call had to make, for a test that a
    /// screen gets no dearer. A build with `--release` counts nothing.
    pub fn heaviest_frame(&mut self) -> FrameWork {
        FRAMES.with_borrow_mut(|frames| std::mem::take(&mut frames.heaviest))
    }
}

pub(crate) fn note_element(source: Source) {
    if !IS_DEVELOPMENT {
        return;
    }
    FRAMES.with_borrow_mut(|frames| {
        frames.now.elements += 1;
        if let Some(place) = source.place() {
            *frames.now.made_at.entry(place).or_default() += 1;
        }
    });
}

pub(crate) fn note_text() {
    if IS_DEVELOPMENT {
        FRAMES.with_borrow_mut(|frames| frames.now.texts += 1);
    }
}

pub(crate) fn end_frame() {
    if !IS_DEVELOPMENT {
        return;
    }
    let crowded = FRAMES.with_borrow_mut(|frames| {
        let mut now = std::mem::take(&mut frames.now);
        now.closures = take_runs();
        let crowded = crowded_place(&now).filter(|(place, _)| frames.told.insert(place));
        if now.weight() > frames.heaviest.weight() {
            frames.heaviest = now;
        }
        crowded
    });
    if let Some((place, count)) = crowded {
        eprintln!(
            "{place}: {count} elements were made here for one frame, more than a phone makes while \
             it lasts. If they are the rows of something that scrolls, `list_of` makes those that \
             are in sight, and the others as they come near"
        );
    }
}

fn crowded_place(frame: &FrameWork) -> Option<(Place, u32)> {
    if frame.elements < MOST_AT_ONCE {
        return None;
    }
    let most = frame.places().into_iter().next();
    most.filter(|(_, count)| *count >= MOST_AT_ONCE)
}

pub(crate) fn forget() {
    let _ = take_runs();
    FRAMES.with_borrow_mut(|frames| *frames = Frames::default());
}
