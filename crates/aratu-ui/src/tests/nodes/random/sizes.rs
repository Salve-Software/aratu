//! The sizes that elements tell a signal, by their numbers.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::{Signal, signal};

thread_local! {
    static SIZES: RefCell<HashMap<u32, Signal<[f32; 2]>>> = RefCell::default();
}

pub(super) fn told_size(id: u32) -> Signal<[f32; 2]> {
    let size = signal([0.0; 2]);
    SIZES.with_borrow_mut(|sizes| sizes.insert(id, size));
    size
}

pub(super) fn size_of(id: u32) -> Option<[f32; 2]> {
    let told = SIZES.with_borrow(|sizes| sizes.get(&id).copied());
    let told = told.filter(|size| size.is_alive());
    told.map(Signal::get_untracked)
}
