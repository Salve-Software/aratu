//! What a signal does on the screen, to tell what moves for a user who asked for less motion.

use std::cell::Cell;

use aratu_reactive::{Effect, Signal, untrack};

use super::baking::unbake;
use super::bindings::{PAINTS, Pose};
use super::moving::Part;
use super::nodes::ROOT;
use super::{read, rest, with};
use crate::animation::less::{PLACES, judge, judge_again};
#[cfg(feature = "hosted")]
use crate::apps::Kept;

thread_local! {
    static IS_ASKED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Shown {
    Nothing,
    Fades,
    Turns,
    Moves,
    Unknown,
}

impl Shown {
    fn of(part: Part) -> Self {
        match part {
            Part::Opacity | Part::ClipRadius => Self::Fades,
            Part::Rotation => Self::Turns,
            Part::Offset
            | Part::Scale
            | Part::Slide
            | Part::Map
            | Part::Layout
            | Part::Closed
            | Part::Lag
            | Part::Progress => Self::Moves,
        }
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&IS_ASKED, false);
}

pub(crate) fn is_asked() -> bool {
    IS_ASKED.get()
}

pub(super) fn ask(is_less: bool) {
    if IS_ASKED.replace(is_less) != is_less {
        unbake();
        judge_again();
        note_started();
        with(|host| {
            if is_less {
                host.set_shared_elements_aside(ROOT);
            } else {
                host.bring_shared_elements(ROOT);
            }
        });
    }
}

// An animation is judged at the end of the flush, when it is known what reads its signal.
pub(crate) fn note_started() {
    rest::note_change();
    if is_asked() {
        with(|host| host.motions.may_retry = true);
    }
}

pub(super) fn judge_if_asked() {
    if is_asked() {
        judge();
    }
}

// A memo beside effects tells them something else, as whether a sheet shows at all.
pub(crate) fn shown_by(signal: Signal<f32>, places: [f32; PLACES]) -> Shown {
    let (readers, has_memos) = signal.direct_readers();
    let readers = readers.into_iter();
    let shown = readers.map(|reader| shown_in(reader, signal, places)).max();
    shown.unwrap_or(if has_memos {
        Shown::Unknown
    } else {
        Shown::Nothing
    })
}

fn shown_in(reader: Effect, signal: Signal<f32>, places: [f32; PLACES]) -> Shown {
    if reader.mark() == PAINTS {
        return Shown::Fades;
    }
    let Some((_, moving)) = read(|host| host.moving_pane(reader)) else {
        return Shown::Unknown;
    };
    let now = signal.get_untracked();
    let poses: [Vec<Pose>; PLACES] = untrack(|| {
        places.map(|place| {
            signal.set_untracked(place);
            moving.poses().collect()
        })
    });
    signal.set_untracked(now);
    let [first, others @ ..] = &poses;
    let pairs = others.iter().flat_map(|poses| first.iter().zip(poses));
    let others = pairs.filter(|(one, other)| one != other);
    let shown = others.map(|(one, _)| Shown::of(one.part()));
    shown.max().unwrap_or(Shown::Nothing)
}
