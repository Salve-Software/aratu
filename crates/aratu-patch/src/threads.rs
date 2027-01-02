//! Values of a patch that each thread has for itself. They are asked for as those of a program are, by a function that
//! each of them tells.

use std::arch::naked_asm;
use std::ffi::{c_int, c_ulong, c_void};
use std::ptr;

use crate::patch::{Data, OfThread};

#[repr(C)]
struct Value {
    find: unsafe extern "C" fn(),
    all: &'static All,
    inside: usize,
}

struct All {
    key: c_ulong,
    first: *const u8,
    size: usize,
}

unsafe extern "C" {
    fn pthread_key_create(
        key: *mut c_ulong,
        at_the_end: unsafe extern "C" fn(*mut c_void),
    ) -> c_int;
    fn pthread_getspecific(key: c_ulong) -> *mut c_void;
    fn pthread_setspecific(key: c_ulong, value: *const c_void) -> c_int;
    fn posix_memalign(at: *mut *mut c_void, alignment: usize, size: usize) -> c_int;
    fn free(at: *mut c_void);
}

pub(crate) unsafe fn prepare(data: *mut u8, of_thread: &OfThread) {
    if of_thread.places.is_empty() {
        return;
    }
    let mut key = 0;
    // SAFETY: the key has a place, and what it has is from `own`.
    let error = unsafe { pthread_key_create(&raw mut key, free) };
    assert_eq!(error, 0, "the system has no more values for each thread");
    let all = Box::leak(Box::new(All {
        key,
        first: data.wrapping_add(of_thread.start as usize),
        size: of_thread.size as usize,
    }));
    for (at, inside) in &of_thread.places {
        let value = Value {
            find,
            all,
            inside: *inside as usize,
        };
        // SAFETY: a patch that was read has the places of its values inside of its data.
        unsafe {
            data.add(*at as usize)
                .cast::<Value>()
                .write_unaligned(value);
        }
    }
}

unsafe extern "C" fn own(value: *const Value) -> *mut u8 {
    // SAFETY: `find` is only in values that `prepare` wrote, and its caller gives the one that it is in.
    unsafe {
        let Value { all, inside, .. } = &*value;
        let mut own = pthread_getspecific(all.key);
        if own.is_null() {
            let error = posix_memalign(&raw mut own, Data::ALIGNMENT as usize, all.size.max(1));
            assert_eq!(error, 0, "no memory is left for a thread");
            ptr::copy_nonoverlapping(all.first, own.cast(), all.size);
            pthread_setspecific(all.key, own);
        }
        own.cast::<u8>().add(*inside)
    }
}

// A compiler expects that this changes no register but the first.
#[unsafe(naked)]
unsafe extern "C" fn find() {
    naked_asm!(
        "stp x29, x30, [sp, #-208]!",
        "mov x29, sp",
        "stp x1, x2, [sp, #16]",
        "stp x3, x4, [sp, #32]",
        "stp x5, x6, [sp, #48]",
        "stp x7, x8, [sp, #64]",
        "stp q0, q1, [sp, #80]",
        "stp q2, q3, [sp, #112]",
        "stp q4, q5, [sp, #144]",
        "stp q6, q7, [sp, #176]",
        "bl {own}",
        "ldp x1, x2, [sp, #16]",
        "ldp x3, x4, [sp, #32]",
        "ldp x5, x6, [sp, #48]",
        "ldp x7, x8, [sp, #64]",
        "ldp q0, q1, [sp, #80]",
        "ldp q2, q3, [sp, #112]",
        "ldp q4, q5, [sp, #144]",
        "ldp q6, q7, [sp, #176]",
        "ldp x29, x30, [sp], #208",
        "ret",
        own = sym own,
    )
}
