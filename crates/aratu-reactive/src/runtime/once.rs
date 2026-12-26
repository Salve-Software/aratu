//! Signals that were read as an element was described, where nothing follows them. In development, the
//! first change of one is told, with the line that read it.

use std::cell::{Cell, RefCell};
use std::panic::Location;
use std::thread::LocalKey;

use super::nodes::{Kind, NodeId};
use super::with;

type Place = &'static Location<'static>;

const MOST_READS: usize = 1_024;
const IS_DEVELOPMENT: bool = cfg!(debug_assertions);

#[derive(Clone, Copy)]
struct Read {
    signal: NodeId,
    owner: NodeId,
    at: Place,
}

#[derive(Default)]
struct Reads {
    waiting: Vec<Read>,
    told: Vec<Place>,
}

thread_local! {
    static IS_DESCRIBING: Cell<bool> = const { Cell::new(false) };
    static READER: Cell<Option<Place>> = const { Cell::new(None) };
    static READS: RefCell<Reads> = RefCell::default();
}

pub(crate) fn describing<R>(is_describing: bool, f: impl FnOnce() -> R) -> R {
    if !IS_DEVELOPMENT {
        return f();
    }
    let _around = Restore(&IS_DESCRIBING, IS_DESCRIBING.replace(is_describing));
    f()
}

#[cfg_attr(debug_assertions, track_caller)]
pub(crate) fn reading<R>(f: impl FnOnce() -> R) -> R {
    if !IS_DEVELOPMENT {
        return f();
    }
    let reader = READER.get().unwrap_or(Location::caller());
    let _around = Restore(&READER, READER.replace(Some(reader)));
    f()
}

#[cfg_attr(debug_assertions, track_caller)]
pub(crate) fn note_read(signal: NodeId) {
    if !IS_DEVELOPMENT || !IS_DESCRIBING.get() {
        return;
    }
    let (context, is_signal) = with(|runtime| {
        let node = runtime.node(signal);
        let is_signal = node.is_some_and(|node| node.kind == Kind::Signal);
        (runtime.context, is_signal)
    });
    if !is_signal || context.observer != NodeId::NONE {
        return;
    }
    let read = Read {
        signal,
        owner: context.owner,
        at: READER.get().unwrap_or(Location::caller()),
    };
    READS.with_borrow_mut(|reads| {
        if reads.waiting.len() == MOST_READS {
            reads.waiting.retain(Read::is_alive);
        }
        if reads.waiting.len() < MOST_READS && !reads.told.contains(&read.at) {
            reads.waiting.push(read);
        }
    });
}

pub(crate) fn tell_change(changed: NodeId) {
    if !IS_DEVELOPMENT || READS.with_borrow(|reads| reads.waiting.is_empty()) {
        return;
    }
    let told = READS.with_borrow_mut(|reads| {
        let is_changed = |read: &mut Read| read.signal == changed;
        let changed: Vec<Read> = reads.waiting.extract_if(.., is_changed).collect();
        let before = reads.told.len();
        for read in changed.iter().filter(|read| read.is_alive()) {
            if !reads.told.contains(&read.at) {
                reads.told.push(read.at);
            }
        }
        reads.told[before..].to_vec()
    });
    for place in told {
        eprintln!(
            "{place}: a signal was read here once, as the screen was described, and has changed \
             since. What was made of it is old: give the signal itself, `text(count)`, the function \
             itself, `background(theme::surface)`, or a closure that reads it, \
             `text(move || format!(\"{{}} left\", count.get()))`. What is meant to be read once is \
             read with `get_untracked`"
        );
    }
}

impl Read {
    fn is_alive(&self) -> bool {
        with(|runtime| runtime.node(self.signal).is_some() && runtime.node(self.owner).is_some())
    }
}

struct Restore<T: Copy + 'static>(&'static LocalKey<Cell<T>>, T);

impl<T: Copy> Drop for Restore<T> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Scope, Signal, effect, scope, signal, untrack};

    fn screen(describe: impl FnOnce()) -> Scope {
        let (screen, ()) = scope(|| describing(true, describe));
        screen
    }

    fn told() -> Vec<u32> {
        READS.with_borrow(|reads| reads.told.iter().map(|place| place.line()).collect())
    }

    fn read(count: Signal<i32>) {
        let _once = count.get();
    }

    #[test]
    fn a_signal_that_was_read_once_is_told_when_it_changes() {
        let count = signal(1);
        screen(|| read(count));
        assert!(told().is_empty(), "nothing is old yet");
        count.set(2);
        count.set(3);
        assert_eq!(told().len(), 1, "once for each line");
    }

    #[test]
    fn what_follows_a_signal_or_reads_it_once_on_purpose_is_not_told() {
        let count = signal(1);
        screen(|| {
            effect(move || read(count));
            untrack(|| read(count));
            let _on_purpose = count.get_untracked();
        });
        count.set(2);
        screen(|| read(count)).dispose();
        count.set(3);
        assert!(told().is_empty(), "nor what its screen took along");
    }

    #[test]
    fn the_line_that_is_told_is_that_of_the_app() {
        #[track_caller]
        fn window_width(width: Signal<i32>) -> i32 {
            reading(|| width.get())
        }
        let width = signal(390);
        screen(|| {
            window_width(width);
        });
        let line = line!() - 2;
        width.set(844);
        assert_eq!(told(), [line]);
    }
}
