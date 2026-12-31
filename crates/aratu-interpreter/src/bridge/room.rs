//! The stack of the interpreter. That of the thread belongs to the functions that it runs.

use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::mem::{MaybeUninit, offset_of};
use std::ptr;
use std::sync::OnceLock;

use crate::cpu::Cpu;

const SEGMENT: usize = 256 * 1024;
const LEAST: u64 = 16 * 1024;

type Segment = Box<[MaybeUninit<u128>]>;
type Segments = Vec<Segment>;
#[cfg(target_vendor = "apple")]
type Key = std::ffi::c_ulong;
#[cfg(not(target_vendor = "apple"))]
type Key = std::ffi::c_uint;

unsafe extern "C" {
    fn pthread_key_create(key: *mut Key, at_the_end: unsafe extern "C" fn(*mut c_void)) -> c_int;
    fn pthread_setspecific(key: Key, value: *const c_void) -> c_int;
}

#[repr(C)]
pub(crate) struct Room {
    top: Cell<u64>,
    bottom: Cell<u64>,
    segments: Cell<*mut Segments>,
    running: Cell<*const Cpu>,
}

#[derive(Clone, Copy)]
pub(crate) struct Before {
    top: u64,
    bottom: u64,
    pub(super) running: *const Cpu,
}

thread_local! {
    static ROOM: Room = const {
        Room {
            top: Cell::new(0),
            bottom: Cell::new(0),
            segments: Cell::new(ptr::null_mut()),
            running: Cell::new(ptr::null()),
        }
    };
}

pub(super) fn of_this_thread() -> *const Room {
    ROOM.with(ptr::from_ref)
}

impl Room {
    pub(super) const RUNNING: usize = offset_of!(Self, running);

    pub(super) fn running(&self) -> *const Cpu {
        self.running.get()
    }

    pub(super) fn top(&self) -> u64 {
        self.top.get()
    }

    // The next segment is only for a call that has too little of this one left, and stays for others.
    pub(super) fn make(&self) -> Before {
        if self.segments.get().is_null() {
            self.begin();
        }
        let (top, bottom) = (self.top.get(), self.bottom.get());
        let running = self.running.get();
        if top - bottom < LEAST {
            // SAFETY: only this thread has them, which is not in `go_on_in`.
            let segments = unsafe { &*self.segments.get() };
            let is_this = |segment: &Segment| segment.as_ptr() as u64 == bottom;
            let this = segments.iter().position(is_this);
            self.go_on_in(this.map_or(0, |this| this + 1));
        }
        Before {
            top,
            bottom,
            running,
        }
    }

    pub(super) fn give_back(&self, before: Before) {
        self.top.set(before.top);
        self.bottom.set(before.bottom);
        self.running.set(before.running);
    }

    fn begin(&self) {
        let segments: *mut Segments = Box::into_raw(Box::default());
        self.segments.set(segments);
        // SAFETY: the key is one of `key_of_segments`, and `free` takes what this gives.
        unsafe { pthread_setspecific(key_of_segments(), segments.cast()) };
        self.go_on_in(0);
    }

    fn go_on_in(&self, number: usize) {
        // SAFETY: only this thread has them, and nothing else of it is with them now.
        let segments = unsafe { &mut *self.segments.get() };
        if number == segments.len() {
            segments.push(Box::new_zeroed_slice(SEGMENT / size_of::<u128>()));
        }
        let segment = segments[number].as_ptr_range();
        self.bottom.set(segment.start as u64);
        self.top.set(segment.end as u64);
    }
}

fn key_of_segments() -> Key {
    static KEY: OnceLock<Key> = OnceLock::new();
    *KEY.get_or_init(|| {
        let mut key = 0;
        // SAFETY: the key has a place, and `free` takes what `begin` keeps under it.
        let error = unsafe { pthread_key_create(&raw mut key, free) };
        assert_eq!(error, 0, "the system has no more values for each thread");
        key
    })
}

// What else a thread does as it ends can be data too, and then begins anew: the system comes back here after that.
unsafe extern "C" fn free(segments: *mut c_void) {
    ROOM.with(|room| {
        if room.segments.get() == segments.cast() {
            room.segments.set(ptr::null_mut());
            room.give_back(Before {
                top: 0,
                bottom: 0,
                running: ptr::null(),
            });
        }
    });
    // SAFETY: `begin` made them, and nobody runs in them at the end of the thread.
    drop(unsafe { Box::from_raw(segments.cast::<Segments>()) });
}

#[cfg(test)]
pub(crate) fn fill_with_anything() {
    ROOM.with(|room| {
        let (bottom, top) = (room.bottom.get(), room.top.get());
        // SAFETY: only this thread has it, and nobody runs in what is below the top.
        unsafe { ptr::write_bytes(bottom as *mut u8, 0xa5, (top - bottom) as usize) };
    });
}

#[cfg(test)]
pub(crate) fn count_of_segments() -> usize {
    // SAFETY: only this thread has them.
    ROOM.with(|room| unsafe { room.segments.get().as_ref() }.map_or(0, Vec::len))
}
