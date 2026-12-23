//! The signals of Aratu with an interface in C, for other languages and frameworks. The values stay
//! in the language that uses it, as `include/aratu_reactive.h` explains.

#![expect(unsafe_code, reason = "calls functions of C and is called by them")]

use std::cell::Cell;
use std::ffi::c_void;

use aratu_reactive::{Effect, Memo, Scope, Signal, batch, effect, memo, on_cleanup, scope, signal};

/// A function of C with its state.
#[repr(C)]
pub struct Function {
    call: extern "C" fn(*mut c_void),
    state: *mut c_void,
    drop: Option<extern "C" fn(*mut c_void)>,
}

/// A function of C that computes a value, and tells whether it is another one.
#[repr(C)]
pub struct Computation {
    compute: extern "C" fn(*mut c_void) -> bool,
    state: *mut c_void,
    drop: Option<extern "C" fn(*mut c_void)>,
}

impl Function {
    fn call(&self) {
        (self.call)(self.state);
    }
}

impl Drop for Function {
    fn drop(&mut self) {
        if let Some(drop) = self.drop {
            drop(self.state);
        }
    }
}

impl Drop for Computation {
    fn drop(&mut self) {
        if let Some(drop) = self.drop {
            drop(self.state);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_signal_new() -> u64 {
    signal(()).id()
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_signal_read(id: u64) {
    Signal::<()>::from_id(id).get();
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_signal_changed(id: u64) {
    Signal::<()>::from_id(id).update(|()| ());
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_memo_new(computation: Computation) -> u64 {
    let version = Cell::new(0_u64);
    let compute = move || {
        if (computation.compute)(computation.state) {
            version.set(version.get() + 1);
        }
        version.get()
    };
    memo(compute).id()
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_memo_read(id: u64) {
    Memo::<u64>::from_id(id).get();
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_effect_new(function: Function) -> u64 {
    effect(move || function.call()).id()
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_effect_dispose(id: u64) {
    Effect::from_id(id).dispose();
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_scope_new() -> u64 {
    let (scope, ()) = scope(|| ());
    scope.id()
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_scope_run(id: u64, function: Function) {
    Scope::from_id(id).run(|| function.call());
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_scope_dispose(id: u64) {
    Scope::from_id(id).dispose();
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_on_cleanup(function: Function) {
    on_cleanup(move || function.call());
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_batch(function: Function) {
    batch(|| function.call());
}

#[unsafe(no_mangle)]
pub extern "C" fn aratu_untrack(function: Function) {
    aratu_reactive::untrack(|| function.call());
}
