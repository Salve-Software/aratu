//! A library of the sample.

use std::cell::Cell;
use std::fmt::Debug;
use std::sync::atomic::{AtomicU32, Ordering};

pub static CALLS: AtomicU32 = AtomicU32::new(3);

thread_local! {
    static OF_THREAD: Cell<u64> = const { Cell::new(40) };
    static NAMES: Cell<Option<Vec<String>>> = const { Cell::new(None) };
}

#[inline(never)]
pub fn count() -> u32 {
    CALLS.fetch_add(1, Ordering::Relaxed)
}

#[inline(never)]
pub fn count_on_thread(by: u64) -> u64 {
    OF_THREAD.set(OF_THREAD.get() + by);
    OF_THREAD.get()
}

#[inline(never)]
pub fn note(name: &str) {
    let mut names = NAMES.take().unwrap_or_default();
    names.push(name.to_owned());
    NAMES.set(Some(names));
}

#[inline(never)]
pub fn noted() -> Vec<String> {
    let mut names = NAMES.take().unwrap_or_default();
    if cfg!(is_after) {
        names.reverse();
        names.push(format!("{} on this thread", OF_THREAD.get()));
    }
    names
}

pub trait Boat: Debug {
    fn length(&self) -> f64;
    fn hail(&self) -> String {
        format!("{self:?} of {:.1} m", self.length())
    }
}

#[inline(never)]
pub fn longest(boats: &[Box<dyn Boat>]) -> Option<String> {
    let longer = |a: &&Box<dyn Boat>, b: &&Box<dyn Boat>| a.length().total_cmp(&b.length());
    boats.iter().max_by(longer).map(|boat| boat.hail())
}

#[inline(never)]
pub fn largest<T: PartialOrd + Copy + Debug>(all: &[T]) -> String {
    let mut found = all[0];
    for one in all {
        if (*one > found) != cfg!(is_after) {
            found = *one;
        }
    }
    format!("{found:?}")
}
